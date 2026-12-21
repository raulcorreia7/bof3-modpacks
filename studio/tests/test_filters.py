"""Signal tests for the five native texture reconstructions."""

import unittest

import numpy as np
from PIL import Image

from ..processing.filters import FILTERS, clarity, contours, fusion, ink, silk


def gray(values):
    return Image.fromarray(np.asarray(values, dtype=np.uint8)).convert("RGB")


class FilterTests(unittest.TestCase):
    def test_constant_and_thin(self):
        for size in ((1, 1), (3, 1), (1, 5), (21, 7)):
            image = Image.new("RGB", size, (11, 109, 245))
            for name, scale in FILTERS.items():
                with self.subTest(name=name, size=size):
                    result = scale(image)
                    self.assertEqual(result.size, tuple(4 * n for n in size))
                    self.assertEqual(result.mode, "RGB")
                    self.assertEqual(
                        result.getcolors(), [(16 * size[0] * size[1], (11, 109, 245))]
                    )

    def test_distinct_and_repeatable(self):
        values = np.random.default_rng(42).integers(0, 256, (13, 7, 3), dtype=np.uint8)
        image = Image.fromarray(values)
        results = set()
        for scale in FILTERS.values():
            output = scale(image)
            self.assertEqual(output, scale(image))
            results.add(output.tobytes())
        self.assertEqual(len(results), 5)
        np.testing.assert_array_equal(values, np.asarray(image))

    def test_contours_follows_both_diagonals(self):
        for a, b in ((225, 40), (40, 225)):
            image = gray([[a, b], [b, b]])
            smooth = image.resize((8, 8), Image.Resampling.BILINEAR)
            self.assertLess(
                abs(contours(image).getpixel((3, 4))[0] - b),
                abs(smooth.getpixel((3, 4))[0] - b),
            )
            reflected = image.transpose(Image.Transpose.FLIP_LEFT_RIGHT)
            self.assertEqual(
                contours(reflected),
                contours(image).transpose(Image.Transpose.FLIP_LEFT_RIGHT),
            )

    def test_ink_preserves_palette_without_hard_steps(self):
        image = gray([[35, 235]])
        ramp = np.asarray(ink(image))[0, :, 0].astype(int)
        self.assertTrue((np.diff(ramp) >= 0).all())
        self.assertTrue(35 < ramp[3] < 65)
        self.assertTrue(205 < ramp[4] < 235)

    def test_fusion_increases_midrange_contrast(self):
        source = gray([[80, 80, 120, 160, 160]])
        output = np.asarray(fusion(source))
        self.assertLess(output.min(), 80)
        self.assertGreater(output.max(), 160)
        np.testing.assert_array_equal(output[:, :, 0], output[:, :, 1])

    def test_silk_reduces_noise_but_preserves_contours(self):
        image = gray([[91, 109, 91, 109, 91, 109, 210, 210, 210]])
        output = np.asarray(silk(image).resize(image.size, Image.Resampling.BOX))[
            0, :, 0
        ]
        self.assertLess(np.ptp(output[:4]), 10)
        self.assertGreater(int(output[-1]) - int(output[0]), 100)

    def test_deconvolution_is_sharper_without_halos(self):
        image = gray([[52, 52, 52, 195, 195, 195]])
        output = np.asarray(clarity(image))[0, :, 0].astype(int)
        base = np.asarray(image.resize((24, 4), Image.Resampling.BICUBIC))[
            0, :, 0
        ].astype(int)
        self.assertEqual((output.min(), output.max()), (52, 195))
        self.assertGreater(output[12] - output[11], base[12] - base[11])
        self.assertTrue((np.diff(output) >= 0).all())
