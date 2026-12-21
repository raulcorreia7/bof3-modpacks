"""Small synthetic cells test template selection without retail data."""

import string
import unittest

from PIL import Image

from ..artwork.typeface import (
    coverage,
    draw,
    matches,
    render,
    silhouette,
    stencil,
    template,
)


class Typeface(unittest.TestCase):
    def test_templates(self):
        for face, chars, height in (
            ("message", string.ascii_letters + string.digits + 'Ƶ"', 48),
            ("small", string.ascii_letters + string.digits + "×", 32),
            ("ascii", string.digits + "/", 32),
            ("digits", string.digits, 32),
        ):
            for char in chars:
                with self.subTest(face=face, char=char):
                    mask = stencil(template(face, char))
                    self.assertEqual(mask.shape, (height, 32))
                    self.assertGreater(mask.max(), 0.95)
                    self.assertEqual(mask.min(), 0)
        self.assertLess(stencil("O")[22, 14], 0.01)
        self.assertGreater(stencil("e")[26, 15], 0.95)
        self.assertLess(stencil("e")[20, 15], 0.01)
        self.assertIsNone(template("small", "☃"))

    def test_substitute_masks(self):
        for char in string.digits + "?":
            key = template("compact", char)
            self.assertEqual(stencil(key).shape, (20, 24))
            self.assertEqual(silhouette(key).mode, "L")
            self.assertEqual(silhouette(key).size, (24, 20))
        # An open descender separates g from 8 at each size.
        for key, row in (("g", 35), ("smallg", 20)):
            self.assertLess(stencil(key)[row, :9].max(), 0.05)
        # Shadowless glyphs need an ink darker than their original low shade.
        source = Image.new("RGBA", (8, 8), (165, 165, 165, 255))
        source.putpixel((1, 1), (107, 107, 107, 255))
        for key in ("small×", "ascii2"):
            rgb = render(source, key)
            self.assertEqual(rgb.getpixel((0, 0)), (28, 26, 34))
            self.assertEqual(silhouette(key).getpixel((0, 0)), 0)

    def test_shared_outline_uses_ink_positions(self):
        atlas = {}
        for i, char in enumerate("038"):
            original = Image.new("RGBA", (6, 5), (33, 33, 33, 255))
            original.putpixel((i, 1), (165, 165, 165, 255))
            atlas["compact", char] = original
        shaded = Image.new("RGBA", (6, 5), (33, 41, 33, 255))
        shaded.putpixel((1, 1), (165, 82, 82, 255))
        _, info = draw(shaded, atlas, *matches(atlas, {shaded.size}))
        self.assertEqual(info["stencil"], "compact3")
        self.assertEqual(coverage(info), silhouette("compact3"))

    def test_palette_and_shade(self):
        native = Image.new("RGBA", (8, 12), (30, 30, 30, 255))
        native.putpixel((0, 0), (255, 0, 255, 0))
        native.putpixel((1, 1), (200, 200, 200, 255))
        atlas = {("message", "O"): native}
        lookup = matches(atlas, {native.size})
        shaded = Image.new("RGBA", native.size, (20, 15, 12, 255))
        shaded.putpixel((0, 0), (255, 0, 255, 0))
        shaded.putpixel((1, 1), (90, 72, 61, 255))
        before = shaded.tobytes()
        result, info = draw(shaded, atlas, *lookup)
        self.assertEqual(info["kind"], "shade")
        self.assertEqual(info["stencil"], "O")
        self.assertEqual(result.mode, "RGB")
        self.assertEqual(result.size, (32, 48))
        self.assertEqual(shaded.tobytes(), before)
        for (lo, hi), a, b in zip(
            result.getextrema(), (20, 15, 12), (90, 72, 61), strict=True
        ):
            self.assertGreaterEqual(lo, a)
            self.assertLessEqual(hi, b)

    def test_flat_and_transparent(self):
        self.assertIsNone(render(Image.new("RGBA", (3, 4), (255, 255, 0, 0))).getbbox())
        flat = Image.new("RGBA", (8, 12), (20, 14, 9, 255))
        self.assertEqual(render(flat, "R").getcolors(), [(32 * 48, (20, 14, 9))])

    def test_fragment_is_cut_after_filtering(self):
        cell = Image.new("RGBA", (8, 12), (31, 31, 31, 255))
        cell.putpixel((1, 1), (195, 195, 195, 255))
        atlas = {("message", "R"): cell}
        piece = cell.crop((0, 0, 4, 12))
        lookup = matches(atlas, {piece.size})
        result, info = draw(piece, atlas, *lookup)
        self.assertEqual(info["kind"], "crop")
        self.assertEqual(coverage(info), silhouette("R").crop((0, 0, 16, 48)))
        self.assertEqual(result, render(cell, "R").crop((0, 0, 16, 48)))
        unknown = Image.new("RGBA", piece.size, "yellow")
        self.assertIsNone(draw(unknown, atlas, *lookup)[0])

    def test_shared_masks_do_not_force_a_character(self):
        cell = Image.new("RGBA", (8, 12), (31, 31, 31, 255))
        cell.putpixel((1, 1), (195, 195, 195, 255))
        atlas = {("message", "O"): cell, ("message", "R"): cell}
        lookup = matches(atlas, {cell.size, (4, 12)})
        result, info = draw(cell, atlas, *lookup)
        self.assertIsNone(info["stencil"])
        self.assertEqual(result, render(cell))
        fragment = cell.crop((0, 0, 4, 12))
        result, info = draw(fragment, atlas, *lookup)
        self.assertEqual(info["kind"], "shared")
        self.assertEqual(result, render(fragment))
