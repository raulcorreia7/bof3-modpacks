"""Capture pairs and prepared inputs survive moving a Studio project."""

import errno
import json
import shutil
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
from zipfile import ZipFile

from .. import build, sources
from ..artwork.icons import measured
from .test_extend import capture


class Sources(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.base = Path(tmp.name)
        self.root = self.base / "studio"
        self.root.mkdir()
        self.incoming = self.base / "captures"
        self.incoming.mkdir()
        self.first = capture(self.incoming, 11)
        self.index = self.root / "sources.json"
        self.index.write_text(json.dumps({self.first.stem: str(self.first)}))

    def test_move_installed_and_synthetic_draws_and_repeat(self):
        self.assertEqual(sources.load_sources(self.index)[self.first.stem], self.first)
        old = sources.consolidate(self.root, {})[self.first.stem]
        self.assertTrue(old.samefile(self.first))
        group = self.base / "actors/heroes"
        group.mkdir(parents=True)
        added = capture(group, 20)
        sidecar = added.with_suffix(".json")
        info = json.loads(sidecar.read_bytes())
        info.update(page_x=-1, page_y=-1, observed=False, actorSource="hero:5")
        sidecar.write_text(json.dumps(info))
        entries = sources.discover([group.parent])
        sources.consolidate(self.root, entries)
        original = self.index.stat()
        sources.consolidate(self.root, entries)
        self.assertEqual(self.index.stat().st_ino, original.st_ino)
        self.assertEqual(self.index.stat().st_mtime_ns, original.st_mtime_ns)
        self.assertEqual(
            json.loads(self.index.read_bytes())[added.stem],
            f"work/render/{added.stem.split('-')[1][:2]}/{added.name}",
        )
        shutil.rmtree(self.incoming)
        shutil.rmtree(group)
        relocated = self.root.rename(self.base / "moved")
        paths = build.sources(relocated)
        self.assertEqual(set(paths), {added.stem, self.first.stem})
        self.assertTrue(all(path.is_relative_to(relocated) for path in paths.values()))
        self.assertEqual(
            json.loads(paths[added.stem].with_suffix(".json").read_bytes()), info
        )
        for key, path in paths.items():
            self.assertEqual(
                measured(key, path.read_bytes(), (), paths), key == self.first.stem
            )

    def test_copy_and_cross_volume_fallback(self):
        for copy in (False, True):
            root = self.base / str(copy)
            with patch.object(
                Path, "hardlink_to", side_effect=OSError(errno.EXDEV, "cross device")
            ) as link:
                paths = sources.consolidate(
                    root, sources.discover([self.incoming]), copy=copy
                )
            self.assertEqual(link.call_count, 0 if copy else 2)
            local = paths[self.first.stem]
            for path in (local, local.with_suffix(".json")):
                external = self.incoming / path.name
                self.assertEqual(path.read_bytes(), external.read_bytes())
                self.assertFalse(path.samefile(external))

    def test_portable_rebuild_scales_only_render_art(self):
        inputs = sources.consolidate(self.root, {})
        name = "faithful-icons-01.pk4"
        image = self.first.stem + ".png"
        layers = {"render": b"old", "brightmaps": b"native", "coverage": b"mask"}
        with ZipFile(self.root / name, "w") as archive:
            for layer, data in layers.items():
                archive.writestr(f"media/{layer}/{image}", data)
        destination = self.base / "packs"
        with patch.object(build, "upscale", return_value=b"new") as scale:
            build.build_packs(self.root, destination, inputs, None)
            scale.assert_called_once()
        layers["render"] = b"new"
        with ZipFile(destination / name) as archive:
            for layer, data in layers.items():
                self.assertEqual(archive.read(f"media/{layer}/{image}"), data)

    def test_missing_or_damaged_input_does_not_modify_project(self):
        manifest = self.index.read_bytes()
        raw = self.first.read_bytes()
        info = self.first.with_suffix(".json")
        original = json.loads(info.read_bytes())
        for data, metadata in (
            (bytes(len(raw)), original),
            (raw, {**original, "id": "different"}),
            (raw, {**original, "width": 4}),
        ):
            self.first.write_bytes(data)
            info.write_text(json.dumps(metadata))
            with self.assertRaisesRegex(ValueError, "Capture mismatch"):
                sources.consolidate(self.root, {})
        info.unlink()
        with self.assertRaises(FileNotFoundError):
            sources.consolidate(self.root, {})
        self.assertEqual(list(self.root.iterdir()), [self.index])
        self.assertEqual(self.index.read_bytes(), manifest)

    def test_conflict_and_rollback_preserve_existing_pairs(self):
        sources.consolidate(self.root, {}, copy=True)
        previous = self.index.read_bytes()
        self.first.write_bytes(b"edited")
        with self.assertRaisesRegex(ValueError, "Conflicting capture"):
            sources.consolidate(self.root, sources.discover([self.incoming]))
        new = capture(self.incoming, 24)
        with (
            patch.object(Path, "replace", side_effect=OSError("cannot install")),
            self.assertRaisesRegex(OSError, "cannot install"),
        ):
            sources.consolidate(self.root, {new.stem: new})
        self.assertEqual(self.index.read_bytes(), previous)
        self.assertEqual([p.name for p in self.root.rglob("*.bin")], [self.first.name])
        self.assertEqual(len(list(self.root.rglob("*.json"))), 2)

    def test_relative_paths_cannot_escape_the_project(self):
        self.index.write_text(
            json.dumps({self.first.stem: "../captures/" + self.first.name})
        )
        with self.assertRaisesRegex(ValueError, "Invalid relative path"):
            sources.load_sources(self.index)

    def test_external_links_are_materialized_on_import(self):
        stored = self.first.rename(self.base / "original.bin")
        try:
            self.first.symlink_to(stored)
        except OSError as exc:
            self.skipTest(f"Local filesystem cannot create a test symlink: {exc}")
        local = sources.consolidate(self.root, {})[self.first.stem]
        self.assertFalse(local.is_symlink())
        self.assertEqual(local.read_bytes(), stored.read_bytes())

    def test_prepared_reads_local_and_external_paths_without_mutating_the_index(self):
        t2 = self.root / "work/t2-prepared"
        (t2 / "sprites").mkdir(parents=True)
        meta = t2 / "sprites/sheet.json"
        meta.touch()
        external = self.base / "other/work/t2-prepared/sprites"
        record = {
            "json": str(external / "sheet.json"),
            "frames_dir": str(external / "external_frames"),
            "path": "sprites/sheet.png",
            "source": "BIN/TEST.EMI",
        }
        audio = {"sidecar": "work/t2-prepared/audio/bank.json"}
        index = t2 / "prepared.json"
        doc = {"sprites": [record], "banks": [audio]}
        index.write_text(json.dumps(doc))
        loaded = sources.load_prepared(t2, "sprites", "banks")
        self.assertEqual(
            loaded["sprites"][0],
            {**record, "json": str(meta), "path": str(t2 / "sprites/sheet.png")},
        )
        self.assertEqual(loaded["banks"][0]["sidecar"], str(t2 / "audio/bank.json"))
        self.assertEqual(json.loads(index.read_bytes()), doc)
