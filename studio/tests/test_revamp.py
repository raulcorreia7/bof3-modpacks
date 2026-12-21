"""Source fidelity checks for Revamp's base RGB treatment."""

import unittest
from io import BytesIO

import numpy as np
from PIL import Image

from ..processing.treatment import Treatment, revamp
from ..project.process import image4x


class Revamp(unittest.TestCase):
    def test_exact_centers_and_bounded_native_drift(self):
        src = np.random.default_rng(42).integers(0, 256, (11, 17, 3), dtype=np.uint8)
        image = Image.fromarray(src)
        for group in (
            "terrain",
            "sprites",
            "heroes",
            "portraits",
            "vfx",
            "lettering",
            "icons",
        ):
            with self.subTest(group=group):
                result = Treatment("revamp").render({"sample": image}, group)["sample"]
                self.assertEqual((result.mode, result.size), ("RGB", (68, 44)))
                pixels = np.asarray(result)
                blocks = pixels.reshape(11, 4, 17, 4, 3)
                for y in (1, 2):
                    for x in (1, 2):
                        np.testing.assert_array_equal(blocks[:, y, :, x], src)
                # Four center values stay exact. Only twelve rounded values
                # can contribute up to 0.5 each to the block's error.
                limit = 3 if group in ("lettering", "icons") else 5
                error = np.abs(blocks.mean((1, 3)) - src)
                self.assertLessEqual(error.max(), limit + 6 / 16)
                self.assertGreater(error.max(), 0)
        np.testing.assert_array_equal(np.asarray(image), src)

    def test_no_ringing_or_direction_bias(self):
        src = np.array(
            [[[12, 190, 20], [243, 220, 0]], [[108, 30, 3], [12, 190, 20]]], np.uint8
        )
        out = np.asarray(revamp(Image.fromarray(src), "forms"))
        for y in range(8):
            for x in range(8):
                region = src[
                    max(0, (y - 2) // 4) : (y + 2) // 4 + 1,
                    max(0, (x - 2) // 4) : (x + 2) // 4 + 1,
                ]
                self.assertTrue((out[y, x] >= region.min((0, 1))).all())
                self.assertTrue((out[y, x] <= region.max((0, 1))).all())
        mirrored = revamp(Image.fromarray(src[:, ::-1]), "forms")
        np.testing.assert_array_equal(np.asarray(mirrored), out[:, ::-1])
        self.assertEqual(
            revamp(Image.new("RGB", (1, 1), "red"), "map").getcolors(),
            [(16, (255, 0, 0))],
        )

    def test_cutouts_and_stp_keep_straight_rgb(self):
        # Invisible magenta must not bleed onto a translucent pixel. Its
        # STP coverage must not be applied twice during project export.
        source = Image.new("RGBA", (3, 1), (255, 0, 255, 0))
        source.putpixel((1, 0), (16, 192, 248, 128))
        data = BytesIO()
        source.save(data, format="PNG")
        with Image.open(data) as image:
            preview = image4x(image, "revamp", "vfx")
            self.assertEqual(image.tobytes(), source.tobytes())
        self.assertEqual(preview.convert("RGB").getcolors(), [(48, (16, 192, 248))])
        self.assertEqual(
            preview.getchannel("A").tobytes(),
            source.getchannel("A").resize((12, 4), Image.Resampling.NEAREST).tobytes(),
        )
