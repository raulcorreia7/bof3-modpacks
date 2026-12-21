"""Reassign texture ownership without regenerating art or changing unrelated files."""

import json
import tempfile
import unittest
from io import BytesIO
from pathlib import Path
from unittest.mock import patch
from zipfile import ZipFile

from PIL import Image

from faithful import catalog
from pack_writer import write_pack

from ..project.regroup import regroup, selection
from ..styles import EDITIONS, edition_root
from ..verify import verify_pack

A, B, C = (f"2x2-{i:016x}" for i in range(3))


def png(size, mode):
    buf = BytesIO()
    Image.new(mode, (size, size), 128).save(buf, "PNG")
    return buf.getvalue()


class Regroup(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        (self.root / "sources.json").write_text('{"existing":"capture.bin"}')
        metadata = []
        for group, keys in (("commands", [A]), ("camp", [B, C])):
            pack = group + "-01"
            folder = self.root / "originals" / ("faithful-" + pack)
            folder.mkdir(parents=True)
            for key in keys:
                metadata.append({"id": key, "pack": folder.name})
                (folder / f"{key}.png").write_bytes(png(2, "RGBA"))
            for edition in EDITIONS:
                base = edition_root(self.root, edition)
                stem = edition + "-" + pack
                preview = base / "upscaled" / stem
                preview.mkdir(parents=True)
                packs = base / "packs"
                packs.mkdir(exist_ok=True)
                entries = {
                    "mod.toml": f'api_version = 1\nid = "{stem}"\ntextures = true'.encode()
                }
                for key in keys:
                    entries[f"media/render/{key}.png"] = png(8, "RGB")
                    (preview / f"{key}.png").write_bytes(png(8, "RGBA"))
                if A in keys:
                    entries[f"media/brightmaps/{A}.png"] = png(2, "L")
                    entries[f"media/coverage/{A}.png"] = png(8, "L")
                write_pack(packs / (stem + ".pk4"), entries)
                catalog(packs, edition)
        (self.root / "originals/textures.json").write_text(json.dumps(metadata))

    def snapshot(self):
        return {
            p.relative_to(self.root): p.read_bytes() if p.is_file() else None
            for p in self.root.rglob("*")
        }

    def test_move(self):
        first = self.root / "index.json"
        second = self.root / "extras.json"
        first.write_text(
            json.dumps([{"key": A, "blank": False}, {"key": C, "blank": True}])
        )
        second.write_text(json.dumps([{"key": B}, {"key": A}]))
        keys = selection([first, second])
        self.assertEqual(keys, {A, B})
        before = self.snapshot()
        regroup(self.root, "icons", keys, dry_run=True)
        self.assertEqual(self.snapshot(), before)
        regroup(self.root, "icons", keys)
        originals = self.root / "originals"
        self.assertFalse((originals / "faithful-commands-01").exists())
        self.assertEqual(
            (self.root / "sources.json").read_bytes(), before[Path("sources.json")]
        )
        self.assertEqual(
            [r["pack"] for r in json.loads((originals / "textures.json").read_text())],
            ["faithful-icons-01", "faithful-icons-01", "faithful-camp-01"],
        )
        for edition in EDITIONS:
            base = edition_root(self.root, edition)
            self.assertFalse((base / "upscaled" / (edition + "-commands-01")).exists())
            packs = base / "packs"
            rows = json.loads((packs / "catalog.json").read_text())["packs"]
            self.assertEqual([r["textures"] for r in rows], [[C], [A, B]])
            for row in rows:
                verify_pack(packs / row["file"], row)
            with ZipFile(packs / rows[-1]["file"]) as z:
                self.assertEqual(z.read(f"media/brightmaps/{A}.png"), png(2, "L"))
                self.assertEqual(z.read(f"media/coverage/{A}.png"), png(8, "L"))
                self.assertEqual(z.read(f"media/render/{B}.png"), png(8, "RGB"))
            for key in keys:
                self.assertEqual(
                    (
                        base / "upscaled" / (edition + "-icons-01") / f"{key}.png"
                    ).read_bytes(),
                    png(8, "RGBA"),
                )

    def test_failed_install_restores_every_file(self):
        before = self.snapshot()
        rename = Path.rename

        def fail(path, dest):
            if (
                path.name == "textures.json"
                and dest == self.root / "originals/textures.json"
            ):
                raise OSError("interrupted")
            return rename(path, dest)

        with (
            patch.object(Path, "rename", fail),
            self.assertRaisesRegex(OSError, "interrupted"),
        ):
            regroup(self.root, "icons", {A, B})
        self.assertEqual(before, self.snapshot())

    def test_preflight(self):
        before = self.snapshot()
        with self.assertRaises(FileExistsError):
            regroup(self.root, "camp", {A})
        with self.assertRaises(ValueError):
            regroup(self.root, "icons", {"missing"})
        self.assertEqual(before, self.snapshot())

    def test_existing_group_part(self):
        regroup(self.root, "camp", {B}, part=4)
        for edition in EDITIONS:
            packs = edition_root(self.root, edition) / "packs"
            rows = json.loads((packs / "catalog.json").read_text())["packs"]
            self.assertEqual(
                {
                    row["file"]: row["textures"]
                    for row in rows
                    if "-camp-" in row["file"]
                },
                {f"{edition}-camp-01.pk4": [C], f"{edition}-camp-04.pk4": [B]},
            )
        with self.assertRaises(FileExistsError):
            regroup(self.root, "camp", {C}, part=4)
        for part in (0, 100):
            with self.assertRaises(ValueError):
                regroup(self.root, "camp", {C}, part=part)
