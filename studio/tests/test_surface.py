"""Surface previews must preserve the art and never infer across UV boundaries."""

import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from io import BytesIO, StringIO
from pathlib import Path
from unittest.mock import patch

import numpy as np
from PIL import Image

from ..artwork import surface
from ..artwork.surface import append_normal, encode, export, relief, stats, tiles


class SurfaceTest(unittest.TestCase):
    def test_isolated_tiles(self):
        image = np.full((64, 128, 4), 255, np.uint8)
        quad = np.array([[0, 0], [60, 0], [0, 60], [60, 60]])
        a = quad / [128, 64]
        b = (quad + [64, 0]) / [128, 64]
        image[20, 70, 3] = 0
        usable = list(tiles([a, b, a], image))
        self.assertEqual(len(usable), 1)
        self.assertEqual(usable[0][:3], (0, 0, 2))
        self.assertEqual(list(tiles([a, b, (quad + [32, 0]) / [128, 64]], image)), [])

    def test_normal_sign_and_bounds(self):
        rgb = np.zeros((64, 64, 3), np.uint8)
        rgb[32:, 32:] = 255
        normal, scores = stats(rgb, relief)
        self.assertLess(normal[50, 32, 0], 0)
        self.assertGreater(normal[32, 50, 1], 0)
        self.assertGreaterEqual(normal[:, :, 2].min(), 0.96)
        self.assertEqual(scores["rotation_error"], 0)
        np.testing.assert_allclose(np.linalg.norm(normal, axis=-1), 1)
        self.assertTrue(np.all(encode(normal)[[0, -1]] == [128, 128, 255]))

    def test_normal_png_preserves_sampler_and_existing_bytes(self):
        document = {"bufferViews": [], "images": [], "textures": []}
        material = {"name": "Test", "alphaMode": "MASK"}
        payload = bytearray(b"old")
        rgb = np.full((64, 64, 3), 128, np.uint8)
        normal = encode(relief(rgb))
        append_normal(document, payload, material, {"sampler": 7}, normal)
        self.assertEqual(material["alphaMode"], "MASK")
        self.assertEqual(payload[:4], b"old\0")
        texture = document["textures"][material["normalTexture"]["index"]]
        self.assertEqual(texture["sampler"], 7)
        with Image.open(BytesIO(payload[4:])) as output:
            self.assertTrue(np.all(np.asarray(output) == [128, 128, 255]))

    def test_partial_library_and_explicit_selection(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            models = root / "materials"
            models.mkdir()
            for name in ("area144.glb", "area002.glb", "custom.glb"):
                (models / name).touch()

            def run(*options):
                command = ["surface", folder, str(root / "output"), *options]
                with (
                    patch.object(sys, "argv", command),
                    patch.object(surface, "export", return_value=(0, [])) as call,
                    redirect_stdout(StringIO()),
                    redirect_stderr(StringIO()),
                ):
                    surface.main()
                return [c.args[0].name for c in call.call_args_list]

            self.assertEqual(run("--all"), ["area002.glb", "area144.glb"])
            self.assertEqual(run("144", "144"), ["area144.glb"])
            for arguments in [[], ["--all", "144"], ["1"], ["--all", "--jobs", "0"]]:
                with self.assertRaises(SystemExit):
                    run(*arguments)

    def test_refuses_to_change_baseline(self):
        with tempfile.TemporaryDirectory() as folder:
            source = Path(folder) / "area075.glb"
            source.touch()
            with self.assertRaisesRegex(ValueError, "baseline"):
                export(source, source.parent, 0)
