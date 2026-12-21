"""Incremental editions share a capture set and publish only completed work."""

import hashlib
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from PIL import Image

from faithful import catalog

from .. import extend
from ..styles import edition_root
from ..textures import index_packs


def capture(folder, color):
    data = bytes([color, 77, 41, 255]) * 64
    digest = 14695981039346656037
    for byte in data:
        digest = ((digest ^ byte) * 1099511628211) & 0xFFFFFFFFFFFFFFFF
    key = f"8x8-{digest:016x}"
    meta = {"id": key, "width": 8, "height": 8, "page_x": 0, "page_y": 0, "bpp": 1}
    (folder / f"{key}.json").write_text(json.dumps(meta))
    path = folder / f"{key}.bin"
    path.write_bytes(data)
    return path


class Extend(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.folder = self.root / "incoming"
        self.folder.mkdir()
        self.old = capture(self.folder, 10)
        self.new = capture(self.folder, 210)
        extend.prepare_captures(self.root, {self.old.stem: self.old}, "first")
        catalog(edition_root(self.root, "faithful") / "packs")
        (self.root / "sources.json").write_text(
            json.dumps({self.old.stem: str(self.old)})
        )

    def snapshot(self):
        return {
            p.relative_to(self.root): p.read_bytes()
            for p in self.root.rglob("*")
            if p.is_file()
        }

    def test_extend_installed_only(self):
        installed = ("faithful", "revamp", "remaster", "hd")
        for edition in installed[1:]:
            extend.build_edition(self.root, edition)
        before = self.snapshot()
        extend.extend(self.root, self.folder, "more")
        for edition in installed:
            dest = edition_root(self.root, edition)
            packs = dest / "packs"
            self.assertEqual(set(index_packs(packs)), {self.old.stem, self.new.stem})
            self.assertEqual(
                (packs / f"{edition}-first-01.pk4").read_bytes(),
                before[(packs / f"{edition}-first-01.pk4").relative_to(self.root)],
            )
            rows = json.loads((packs / "catalog.json").read_text())["packs"]
            self.assertEqual(len(rows), 2)
            for row in rows:
                self.assertEqual(
                    row["sha256"],
                    hashlib.sha256((packs / row["file"]).read_bytes()).hexdigest(),
                )
            with Image.open(
                dest / "upscaled" / f"{edition}-more-01" / f"{self.new.stem}.png"
            ) as image:
                self.assertEqual(image.size, (32, 32))
        self.assertFalse(edition_root(self.root, "rework").exists())
        self.assertEqual(
            len(json.loads((self.root / "originals/textures.json").read_text())), 2
        )
        after = self.snapshot()
        extend.extend(self.root, self.folder, "more")
        self.assertEqual(self.snapshot(), after)

    def test_publish_failure_restores_indexes_and_packs(self):
        before = self.snapshot()
        replace = Path.replace

        def fail(path, target):
            if path.name == "sources.json":
                raise OSError("cannot publish")
            return replace(path, target)

        with (
            patch.object(Path, "replace", fail),
            self.assertRaisesRegex(OSError, "cannot publish"),
        ):
            extend.extend(self.root, self.folder, "more")
        self.assertEqual(self.snapshot(), before)

    def test_rework_failure_leaves_project_unchanged(self):
        from shutil import copytree

        dest = edition_root(self.root, "rework")
        copytree(edition_root(self.root, "faithful"), dest)
        old = dest / "packs/faithful-first-01.pk4"
        old.rename(old.with_name("rework-first-01.pk4"))
        before = self.snapshot()
        args = [
            "extend",
            str(self.root),
            str(self.folder),
            "more",
            "--comfy",
            "engine",
            "--models",
            "weights",
        ]
        with (
            patch("sys.argv", args),
            patch(
                "studio.processing.treatment.Rework",
                side_effect=RuntimeError("model missing"),
            ) as model,
            self.assertRaisesRegex(RuntimeError, "model missing"),
        ):
            extend.main()
        model.assert_called_once_with(Path("engine"), Path("weights"))
        self.assertEqual(self.snapshot(), before)
