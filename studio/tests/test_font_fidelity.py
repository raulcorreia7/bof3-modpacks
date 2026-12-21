"""Small synthetic cells exercise stroke fitting, palette fades and clip bounds."""

import unittest

import numpy as np
from PIL import Image, ImageDraw

from ..artwork import font_fidelity, typeface
from ..processing.benchmark import measure


def cell(high=200, low=32):
    image = Image.new("RGBA", (8, 12))
    draw = ImageDraw.Draw(image)
    draw.rectangle((3, 0, 5, 8), fill=(low, low, low, 255))
    draw.line((4, 0, 4, 7), fill=(high, high, high, 255))
    draw.point((4, 10), fill=(high, high, high, 255))
    return image


class Lettering(unittest.TestCase):
    def test_existing_stencil_weight_and_pixels(self):
        for char, size, weight in (
            ("g", (8, 12), 1.03),
            ("smallW", (8, 8), 1.24),
            ("compact4", (6, 5), 0.85),
        ):
            expected = typeface.rasterize(typeface.STROKES[char], size, weight)
            np.testing.assert_array_equal(typeface.stencil(char), expected)

    def test_two_storey_g(self):
        ink = typeface.rasterize(font_fidelity.PATHS["g"], (8, 12), 1.03)
        self.assertLess(ink[19, 13], 0.05)
        self.assertLess(ink[35, 13], 0.05)
        self.assertGreater(ink[35, :7].max(), 0.95)
        self.assertLess(typeface.stencil("g")[35, :7].max(), 0.05)

    def test_coverage_is_stable_through_fades(self):
        original = cell()
        bright = font_fidelity.finish(original, original, "!")
        for level in [130, 33, 32]:
            source = cell(level)
            image = font_fidelity.finish(source, original, "!")
            self.assertEqual(image.getchannel("A"), bright.getchannel("A"))
            self.assertEqual(image.size, (32, 48))
            self.assertEqual(measure(source, image)["halo_rate"], 0)
            self.assertLessEqual(image.getchannel("R").getextrema()[1], level)

    def test_shadowless_cell_preserves_palette_and_coverage(self):
        source = Image.new("RGBA", (8, 8))
        ImageDraw.Draw(source).rectangle((2, 1, 3, 7), fill=(139, 99, 66, 255))
        image = font_fidelity.finish(source, source, "ascii1")
        colors = {color for _, color in image.getcolors() if color[3]}
        self.assertEqual(colors, {(139, 99, 66, 255)})

    def test_clipped_gutter_cannot_borrow_neighboring_ink(self):
        image = cell()
        left = image.crop((0, 0, 3, 12))
        info = {"kind": "crop", "shape": [("message", "!", 0, 0)]}
        cropped, method = font_fidelity.reconstruct(
            left, info, {("message", "!"): image}
        )
        self.assertEqual(method, "crop")
        self.assertIsNone(cropped.getbbox())

    def test_unknown_strip_preserves_native_coverage(self):
        source = cell()
        output, method = font_fidelity.reconstruct(source, {"kind": "unidentified"}, {})
        self.assertEqual(method, "source")
        expected = source.getchannel("A").resize(output.size, Image.Resampling.NEAREST)
        self.assertEqual(output.getchannel("A"), expected)
        self.assertEqual(measure(source, output)["halo_rate"], 0)
