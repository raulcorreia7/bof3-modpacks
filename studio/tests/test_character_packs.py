"""Small synthetic sprite fixtures for character project and PK4 export."""

import base64
import json
import struct
import tempfile
import unittest
from io import BytesIO
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch
from zipfile import ZipFile

import numpy as np
from PIL import Image

from studio.actors import character_packs as packs
from studio.actors import character_sources


class CharacterPackTests(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        self.pixels = np.array([[[255, 0, 0, 128], [0, 255, 0, 255]]], np.uint8)
        self.original = Image.fromarray(self.pixels[:, ::-1])
        self.cell = packs.Cell(0, 0, True, self.pixels)
        self.key = "2x1-e5d66f76aa2562d2"
        self.ref = "hero-s0:0"
        self.recipe = {"version": 1, "character": "Hero", "edition": "original"}
        tag = {"name": "Cast", "from": 0, "to": 0, "canonical": "hero-s0#0"}
        sheets = {
            "hero-s0": {
                "character": "Hero",
                "animations": [tag, tag | {"from": 1, "to": 1}],
            }
        }
        (self.root / "characters.json").write_text(json.dumps({"sheets": sheets}))

    def test_battle_palette_stp_uses_indices_and_preserves_native(self):
        colors = np.array(
            [[0, 0, 0, 0], [1, 2, 3, 255], [0, 0, 0, 0], [4, 5, 6, 255]], np.uint8
        )
        indices = np.array([[0, 1, 2, 3]], np.uint8)
        shape = [(0, 0, 0, 0, 4, 1, False)]
        cell = next(packs.cells_for((indices, colors), shape, (0, 0), 3))
        indexed, slots, stride = next(
            packs.cells_for((indices, colors), shape, (0, 0), 3, indexed=True)
        )
        self.assertEqual(len(cell), 6)
        np.testing.assert_array_equal(slots, indices)
        np.testing.assert_array_equal(indexed.pixels, cell.pixels)
        self.assertEqual(stride, 3)
        self.assertEqual(cell.pixels[0, :, 3].tolist(), [0, 255, 0, 255])
        self.assertEqual(cell.battle[0, :, 3].tolist(), [0, 128, 128, 255])
        self.assertEqual(list(dict(cell.variants())), ["key", "battleKey"])
        colors[1:3, 3] = 128
        same = next(packs.cells_for((indices, colors), shape, (0, 0), 3))
        self.assertIsNone(same.battle)

    def test_reconstructed_sources_deduplicate_and_preserve_capture_provenance(self):
        self.original.save(self.root / "0000.png")
        self.original.save(self.root / "0001.png")
        colors = self.pixels[0]
        cell = next(
            packs.cells_for(
                (np.array([[0, 1]], np.uint8), colors),
                [(0, 0, 0, 0, 2, 1, True)],
                (0, 0),
                2,
            )
        )
        source = SimpleNamespace(cells=lambda *_: [cell])
        path = self.root / "characters.json"
        doc = packs.read(path)
        doc["sheets"]["hero-s0"]["group"] = "Battle"
        path.write_text(json.dumps(doc))
        (self.root / "originals").mkdir()
        (self.root / "originals/textures.json").write_text("[]")
        out = self.root / "first"
        with patch.object(
            character_sources, "book", return_value=(source, [], self.root)
        ):
            counts = character_sources.build(self.root, out)
            self.assertEqual(counts["total"], 2)
            self.assertEqual(counts["heroes"], 2)
            self.assertEqual(counts["battle"], 1)
            meta = packs.read(out / "heroes" / f"{self.key}.json")
            self.assertFalse(meta["observed"])
            capture = self.root / "capture"
            capture.mkdir()
            (capture / f"{self.key}.bin").write_bytes(
                packs.render_bytes(self.pixels.tobytes())
            )
            meta.update({"page_x": 704, "page_y": 0, "clut": 31744})
            (capture / f"{self.key}.json").write_text(json.dumps(meta))
            target = self.root / "second"
            counts = character_sources.build(self.root, target, [capture])
            self.assertEqual(counts["captured"], 1)
            self.assertTrue(
                packs.read(target / "heroes" / f"{self.key}.json")["observed"]
            )

    def test_texture_codecs(self):
        # Literal AB, followed by a four-byte overlapping copy at ring index 494.
        self.assertEqual(packs.lzss(bytes([3, 65, 66, 238, 17]), 6), b"ABABAB")
        word = sum(value << shift for value, shift in enumerate((0, 5, 10, 16, 21, 26)))
        source = struct.pack("<IHHII", 4, 3, 1, 1, word)
        self.assertEqual(packs.texels(source, 0, 0).tolist(), [[0, 1, 2, 3, 4, 5]])

    def test_mirrored_cell_and_conflicting_revisions(self):
        draws = packs.Draws(self.root)
        edit = packs.scaled(self.original, 4)
        edit.putpixel((0, 0), (2, 3, 4, 255))
        self.assertEqual(
            draws.add([self.cell], self.original, edit, True, self.ref), [self.key]
        )
        rgb, priority = draws.pixels[self.key]
        self.assertEqual(rgb[0, -1].tolist(), [2, 3, 4])
        self.assertEqual(priority[0, -1], 2)
        edit.putpixel((0, 0), (5, 6, 7, 255))
        draws.add([self.cell], self.original, edit, True, self.ref)
        self.assertIn(self.key, draws.failed)
        self.assertFalse(list(draws.packages("Hero", "original", [])))

    def test_uncertain_cells_are_never_published(self):
        colors = self.pixels[0]
        atlas = np.array([[0, 1, 43]], np.uint8)
        shapes = [
            (0, 0, 0, 0, 2, 1, True),
            (2, 0, 2, 0, 1, 1, False),
            (3, 0, 1, 0, 1, 2, False),
        ]
        cells = list(packs.cells_for((atlas, colors), shapes, (0, 0)))
        self.assertIn("Palette index", cells[1].skipped)
        self.assertIn("exceeds upload", cells[2].skipped)
        image = Image.fromarray(packs.compose(cells, (4, 2))[0])
        draws = packs.Draws(self.root)
        self.assertEqual(
            draws.add(cells, image, packs.scaled(image, 4), False, self.ref), [self.key]
        )
        with self.assertRaisesRegex(ValueError, "Original pose"):
            draws.add(
                cells,
                Image.new("RGBA", image.size),
                packs.scaled(image, 4),
                False,
                self.ref,
            )

    def test_recipe_validation(self):
        catalog = packs.Catalog(self.root)
        for override in (
            {"edition": "../tmp"},
            {"clips": []},
            {"clips": ["bogus#1"]},
            {"character": "Other"},
        ):
            with self.assertRaises(ValueError):
                list(packs.requests(catalog, self.recipe | override))
        for edit in (
            {"pngFile": "local.png"},
            {"png": "invalid"},
            {"png": base64.b64encode(packs.encode(Image.new("RGB", (2, 2)))).decode()},
        ):
            with self.assertRaises(ValueError):
                packs.load_edit(edit, self.original)
        for duration in (0, True, 60001):
            with self.assertRaises(ValueError):
                packs.integer(duration, 1, 60000)

    def test_zip_contains_one_editable_copy_and_can_be_rebuilt(self):
        self.original.save(self.root / "0000.png")
        fixture = SimpleNamespace(
            hero={"source": "unit.emi", "animations": [{"animation": 0, "steps": [0]}]},
            scripts=16,
            section=bytes(12) + struct.pack("<I", 22) + bytes([2, 0, 1, 1, 2, 0]),
            anchor=(0, 0),
            cells=lambda *_: [self.cell],
        )
        row = {"duration": 120}
        self.recipe["edits"] = {self.ref: {"duration": 133, "dx": 1, "dy": -1}}
        with patch.object(packs, "book", return_value=(fixture, [row], self.root)):
            source = packs.build(self.root, self.recipe, self.root / "project.zip")
            with ZipFile(source) as bundle:
                project = json.loads(bundle.read("project.json"))
                self.assertEqual(len(project["clips"]), 1)
                clip = project["clips"][0]
                self.assertEqual(clip["aliases"], ["hero-s0#0", "hero-s0#1"])
                self.assertEqual(clip["frames"][0]["duration"], 133)
                self.assertEqual(clip["frames"][0]["dx"], 1)
                self.assertEqual(
                    clip["frames"][0]["cells"],
                    [{"key": self.key, "x": 0, "y": 0, "flip": True}],
                )
                self.assertEqual(clip["motion"], "exported")
                with ZipFile(BytesIO(bundle.read("motion/offsets.pk4"))) as motion:
                    data = motion.read("media/motion/offsets.v1")
                    self.assertEqual(
                        [(x, y) for _, x, y in struct.iter_unpack("<Qbb", data)],
                        [(1, -1)] * 2,
                    )
                mods = [p for p in bundle.namelist() if p.startswith("mods/")]
                self.assertEqual(len(mods), 1)
                with ZipFile(BytesIO(bundle.read(mods[0]))) as mod:
                    image = Image.open(
                        BytesIO(mod.read(f"media/render/{self.key}.png"))
                    )
                    self.assertEqual(image.size, (8, 4))
                bundle.extractall(self.root / "rebuilt")
            recipe = packs.from_project(self.root / "rebuilt/project.json")
            rebuilt = packs.build(self.root, recipe, self.root / "again.zip")
            self.assertEqual(source.read_bytes(), rebuilt.read_bytes())
