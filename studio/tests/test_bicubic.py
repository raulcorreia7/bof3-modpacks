"""Portable browser and local Bicubic replay against the 4× Torch recipe."""

import tempfile
import unittest
from importlib.util import find_spec
from io import BytesIO
from pathlib import Path
from unittest.mock import patch

import numpy as np
from PIL import Image

from ..processing.reconstruct import edge_colors
from ..processing.treatment import Treatment, portable_bicubic
from ..project.browser import preview
from ..project.process import transform


class BicubicTests(unittest.TestCase):
    def test_half_pixel_centres_and_clamping(self):
        image = Image.frombytes("L", (3, 1), bytes([0, 64, 255])).convert("RGB")
        expected = [0, 0, 4, 10, 19, 43, 88, 139, 190, 235, 255, 255]
        for source in (image, image.transpose(Image.Transpose.TRANSPOSE)):
            result = portable_bicubic(source)
            ramp = np.asarray(result)[:, :, 0]
            if source.width == 1:
                ramp = ramp.T
            np.testing.assert_array_equal(ramp, [expected] * 4)

    def test_float32_accumulation_before_byte_truncation(self):
        # Even a constant color can sit just below an integer after Torch's
        # normalized float32 arithmetic. Keep this reference usable without Torch.
        image = Image.new("RGB", (1, 1), (84, 84, 84))
        result = portable_bicubic(image)
        expected = [[83, 83, 83, 83], [83, 84, 83, 84]] * 2
        np.testing.assert_array_equal(np.asarray(result)[:, :, 0], expected)

    def test_local_and_browser_share_padded_rgb_and_nearest_alpha(self):
        source = Image.new("RGBA", (3, 1))
        source.putdata([(30, 190, 240, 255), (40, 180, 90, 127), (255, 0, 0, 0)])
        data = BytesIO()
        source.save(data, format="PNG")
        expected = portable_bicubic(edge_colors(source))
        expected.putalpha(
            source.getchannel("A").resize((12, 4), Image.Resampling.NEAREST)
        )
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            path, target = root / "input.png", root / "output.png"
            path.write_bytes(data.getvalue())
            with (
                patch("sys.modules", {"torch": None}),
                patch(
                    "studio.project.process.subprocess.run", side_effect=AssertionError
                ),
            ):
                rgb = Treatment("bicubic").render({"input": source}, "")["input"]
                np.testing.assert_array_equal(rgb, expected.convert("RGB"))
                transform(path, target, "bicubic", "")
                stream = preview(root, {"method": ["bicubic"]}, data.getvalue())
            for item in (target, stream):
                with Image.open(item) as result:
                    self.assertEqual(result.mode, "RGBA")
                    np.testing.assert_array_equal(result, expected)
            self.assertEqual(path.read_bytes(), data.getvalue())

    @unittest.skipUnless(find_spec("torch"), "optional Torch reference")
    def test_torch_reference_across_strip_seams(self):
        rng = np.random.default_rng(42)
        for shape in ((1, 1), (3, 7), (65, 12), (129, 1)):
            pixels = rng.integers(256, size=(*shape, 4), dtype=np.uint8)
            source = Image.fromarray(pixels)
            ref = Treatment("bicubic").render({"sample": source}, "")["sample"]
            actual = portable_bicubic(edge_colors(source))
            # Other Torch builds can contract multiply-adds differently.
            diff = np.abs(np.asarray(ref, dtype=int) - np.asarray(actual))
            self.assertLessEqual(diff.max(), 1)
