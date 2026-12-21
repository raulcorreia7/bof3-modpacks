"""Small independent actor packs with both PS1 coverage and STP variants."""

import hashlib
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
from zipfile import ZipFile

from PIL import Image

from ..actors import character_stage as stage
from ..actors.character_packs import encode, key_for, render_bytes
from ..project import config
from ..textures import index_packs


def capture(directory, rgba):
    raw = render_bytes(rgba)
    key, sha = key_for(2, 2, rgba)
    directory.mkdir(exist_ok=True, parents=True)
    file = directory / (key + ".bin")
    file.write_bytes(raw)
    stage.record(
        file.with_suffix(".json"),
        {
            "id": key,
            "width": 2,
            "height": 2,
            "page_x": -1,
            "page_y": -1,
            "bpp": 1,
            "clut": -1,
        },
    )
    return key, sha


class ActorStageTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        base = Path(tmp.name)
        self.root = base / "project"
        self.src = base / "cells"
        self.output = base / "new"
        old = self.root / "editions/faithful"
        (old / "packs").mkdir(parents=True)
        (old / "upscaled").mkdir()
        (self.root / "originals").mkdir()
        original = bytes((2, 3, 4, 255)) * 4
        key, sha = capture(base / "existing", original)
        self.existing = key
        stage.record(
            self.root / "originals/textures.json", [{"id": key, "source_sha256": sha}]
        )
        stage.record(
            self.root / "sources.json", {key: str(base / "existing" / (key + ".bin"))}
        )
        stage.write_pack(
            old / "packs/faithful-old-01.pk4",
            {"media/render/" + key + ".png": encode(Image.new("RGB", (8, 8)))},
        )
        stage.catalog(old / "packs")
        draws = {}
        for i, group in enumerate(stage.GROUPS, 1):
            # Two red variants have the same silhouette. Pure black with STP
            # replaces a transparent texel in the third and must stay distinct.
            for blend, black in [(255, 0), (128, 0), (128, 128)]:
                raw = bytes((i, 0, 0, blend, 0, 0, 0, black, 0, 0, 0, 0, 0, 0, 0, 0))
                key, sha = capture(self.src / group, raw)
                draws[key] = {"owner": group, "sha256": sha, "characters": ["Test"]}
        stage.record(self.src / "index.json", {"draws": draws})

    def test_explicit_publish_preserves_project_and_stage(self):
        stage.prepare(self.root, self.src, self.output)
        plan = stage.read(self.output / "plan.json")
        self.assertEqual(len(plan["packs"]), 3)
        with patch.object(stage, "WRITERS", 1):
            stage.render(self.output, "faithful")
        new = self.output / "editions/faithful"
        packs = new / "packs"
        self.assertEqual(len(index_packs(packs)), 9)
        self.assertEqual(len(stage.read(self.root / "sources.json")), 1)
        for label, rows in plan["packs"].items():
            self.assertEqual(sorted(len(keys) for _, keys in rows), [1, 2])
            folder = "faithful-" + label
            keys = next(keys for _, keys in rows if len(keys) == 2)
            a, b = [new / "upscaled" / folder / (key + ".png") for key in keys]
            self.assertTrue(a.samefile(b))
            with Image.open(a) as image:
                self.assertEqual(image.getpixel((0, 0))[3], 255)
                self.assertEqual(image.getpixel((7, 0))[3], 0)
            with ZipFile(packs / (folder + ".pk4")) as archive:
                self.assertEqual(a.read_bytes(), archive.read("media/render/" + b.name))
        before = (packs / "catalog.json").read_bytes()
        self.assertEqual(stage.publish(self.root, self.output), 10)
        self.assertEqual(len(index_packs(self.root / "editions/faithful/packs")), 10)
        installed = self.root / "editions/faithful/upscaled" / folder
        self.assertFalse(a.samefile(installed / a.name))
        self.assertTrue((installed / a.name).samefile(installed / b.name))
        self.assertEqual(before, (packs / "catalog.json").read_bytes())
        self.assertIn(self.existing, stage.read(self.root / "sources.json"))
        with self.assertRaisesRegex(ValueError, "already installed"):
            stage.publish(self.root, self.output)

    def test_managed_stage_can_reopen_relative_sources_after_moving(self):
        config.save(self.root, config.initial("Test game"))
        build = self.root / ".studio/build/validation"
        build.mkdir(parents=True)
        sources = self.src.rename(build / "sources")
        output = build / "character-stage"
        args = [
            "character_stage",
            "prepare",
            "--root",
            str(self.root),
            "--sources",
            str(sources),
            "--stage",
        ]
        with patch.object(sys, "argv", [*args, str(output)]):
            stage.main()
        self.assertEqual(
            stage.read(output / "plan.json")["sources"],
            ".studio/build/validation/sources",
        )
        with (
            patch.object(sys, "argv", [*args, str(self.root / "other")]),
            self.assertRaises(SystemExit),
        ):
            stage.main()
        moved = self.root.rename(self.root.with_name("moved game"))
        result = stage.verify(
            moved, moved / ".studio/build/validation/character-stage", []
        )
        self.assertEqual(len(result), 9)

    def test_source_mutation_is_rejected(self):
        stage.prepare(self.root, self.src, self.output)
        file = next((self.src / "forms").glob("*.bin"))
        file.write_bytes(bytes(16))
        with self.assertRaisesRegex(ValueError, "source changed"):
            stage.verify(self.root, self.output, [])

    def test_hash_collision_does_not_override_an_existing_key(self):
        file = next((self.src / "heroes").glob("*.bin"))
        stage.record(
            self.root / "originals/textures.json",
            [
                {
                    "id": file.stem,
                    "source_sha256": hashlib.sha256(file.read_bytes()).hexdigest(),
                }
            ],
        )
        with self.assertRaisesRegex(ValueError, "Already installed"):
            stage.prepare(self.root, self.src, self.output)
