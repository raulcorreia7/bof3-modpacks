"""Reviewed light masks preserve coverage and reject unrelated sprite keys."""

import unittest

from PIL import Image

from ..artwork.lamps import CANDLES, LANTERNS, SPARKS, mask_for
from ..textures import dimensions


class Lamps(unittest.TestCase):
    def test_lantern_footprint_and_glass(self):
        for key in LANTERNS:
            image = Image.new("RGBA", dimensions(key), "white")
            mask = mask_for(key, image)
            self.assertEqual(mask.mode, "L")
            self.assertEqual(mask.getbbox(), (6, 24, 10, 30))
            self.assertEqual(sum(mask.histogram()[1:]), 20)
            self.assertEqual(mask.getpixel((8, 27)), 255)
            self.assertEqual(mask.getpixel((8, 17)), 0)

    def test_candle_wax_is_dark(self):
        for key in CANDLES:
            image = Image.new("RGBA", dimensions(key), "white")
            image.putpixel((7, 4), (255, 145, 30, 255))
            mask = mask_for(key, image)
            self.assertEqual(mask.getbbox(), (5, 2, 10, 8))
            self.assertEqual(mask.getpixel((7, 4)), 145)
            self.assertEqual(mask.getpixel((7, 8)), 0)

    def test_transparency_and_spark_limit(self):
        for key in (*LANTERNS, *CANDLES, *SPARKS):
            image = Image.new("RGBA", dimensions(key), (255, 255, 255, 0))
            self.assertIsNone(mask_for(key, image).getbbox())
        for key in SPARKS:
            image = Image.new("RGBA", dimensions(key), "white")
            self.assertEqual(mask_for(key, image).getextrema(), (127, 127))

    def test_unrelated_art_and_wrong_scale_rejected(self):
        image = Image.new("RGBA", (16, 40), "orange")
        with self.assertRaisesRegex(ValueError, "Unreviewed"):
            mask_for("16x40-0000000000000000", image)
        with self.assertRaisesRegex(ValueError, "original RGBA"):
            mask_for(LANTERNS[0], image.resize((64, 160)))
