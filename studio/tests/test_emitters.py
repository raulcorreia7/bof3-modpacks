"""Reviewed brightmaps only affect the intended native texels."""

import json
import tempfile
import unittest
from pathlib import Path

from PIL import Image

from ..artwork.emitters import DECISIONS, KIND, REVIEWED, export, mask_for
from ..artwork.lamps import CANDLES, LANTERNS, SPARKS
from ..textures import dimensions


def fixture(family, color=(255, 190, 50, 255)):
    key = REVIEWED[family][0]
    return key, Image.new("RGBA", dimensions(key), color)


class Emitters(unittest.TestCase):
    def test_exact_owners_and_native_coverage(self):
        self.assertEqual(len(KIND), sum(map(len, REVIEWED.values())))
        self.assertEqual(DECISIONS.keys(), REVIEWED.keys())
        self.assertFalse(set(KIND).intersection((*CANDLES, *LANTERNS, *SPARKS)))
        for key in KIND:
            image = Image.new("RGBA", dimensions(key), (255, 180, 0, 0))
            mask = mask_for(key, image)
            self.assertEqual(mask.mode, "L")
            self.assertEqual(mask.size, image.size)
            self.assertIsNone(mask.getbbox())
        key, image = fixture("lava")
        with self.assertRaisesRegex(ValueError, "Unreviewed"):
            mask_for("16x16-0000000000000000", image)
        with self.assertRaisesRegex(ValueError, "original RGBA"):
            mask_for(key, image.convert("RGB"))
        with self.assertRaisesRegex(ValueError, "original RGBA"):
            mask_for(key, image.resize((64, 64)))

    def test_lava_excludes_crust_and_atlas_neighbors(self):
        key, image = fixture("lava_edge", (247, 132, 0, 255))
        image.putpixel((0, 0), (198, 0, 0, 255))
        image.putpixel((1, 0), (255, 255, 255, 255))
        image.putpixel((2, 0), (247, 132, 0, 0))
        mask = mask_for(key, image)
        self.assertEqual(mask.getbbox(), (0, 0, 32, 32))
        self.assertEqual(list(mask.tobytes()[:4]), [0, 0, 0, 116])
        self.assertIsNone(mask_for(*fixture("fissure", "gray")).getbbox())
        self.assertIsNone(mask_for(*fixture("fissure", "blue")).getbbox())

    def test_additive_fire_keeps_occluding_rim_dark(self):
        key, image = fixture("campfire", (198, 132, 90, 255))
        image.putpixel((10, 5), (181, 140, 115, 255))
        image.putpixel((10, 6), (206, 181, 165, 255))
        mask = mask_for(key, image)
        self.assertEqual(mask.getbbox(), (10, 5, 11, 7))
        self.assertEqual(mask.histogram()[255], 2)

    def test_wicks_exclude_wax_wall_and_smoke(self):
        for kind, pixels in (
            ("wall_candle", 4),
            ("wall_torch", 10),
            ("candle", 30),
            ("candle_row", 120),
            ("candelabrum", 90),
        ):
            mask = mask_for(*fixture(kind))
            self.assertEqual(sum(mask.histogram()[1:]), pixels)
        mask = mask_for(*fixture("candelabrum"))
        for x, y in ((6, 15), (15, 10), (24, 8)):
            self.assertGreater(mask.getpixel((x, y)), 0)
            self.assertEqual(mask.getpixel((x, y + 1)), 0)
        self.assertEqual(mask_for(*fixture("hearth_pair")).getbbox(), (0, 0, 64, 16))
        self.assertEqual(mask_for(*fixture("hearth_strip")).getbbox(), (0, 0, 128, 16))

    def test_dauna_color_limits(self):
        self.assertIsNone(mask_for(*fixture("crystal", "white")).getbbox())
        self.assertEqual(
            mask_for(*fixture("crystal", (140, 123, 214, 255))).getextrema(), (134, 134)
        )
        self.assertIsNone(mask_for(*fixture("burst", (255, 41, 0, 255))).getbbox())
        self.assertEqual(mask_for(*fixture("burst", "white")).getextrema(), (127, 127))

    def test_indexed_subset_and_no_overwrite(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            originals = root / "originals"
            owner = originals / "faithful-camp-01"
            owner.mkdir(parents=True)
            key, image = fixture("campfire")
            image.save(owner / f"{key}.png")
            rows = [
                {
                    "id": key,
                    "pack": owner.name,
                    "clut": 0x78CF,
                    "source_sha256": "a" * 64,
                },
                {"id": "32x32-0000000000000000", "pack": "faithful-menus-01"},
            ]
            (originals / "textures.json").write_text(json.dumps(rows))
            output = root / "output"
            records = export(root, output)
            self.assertEqual([r["key"] for r in records], [key])
            with Image.open(output / "edits/brightmaps" / f"{key}.png") as mask:
                self.assertEqual(mask.mode, "L")
                self.assertEqual(mask.size, image.size)
            self.assertTrue((output / "contact.png").is_file())
            with self.assertRaises(FileExistsError):
                export(root, output)
