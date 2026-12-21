"""Check model dispatch and independent crops. BOF3_TEST_NETWORKS=1 also runs ComfyUI."""

import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

from PIL import Image

from ..processing.networks import (
    MODELS,
    FaithfulWorld,
    Network,
    model_paths,
    model_python,
)


class Networks(unittest.TestCase):
    def setUp(self):
        self.network = Network.__new__(Network)
        self.network.model = Mock()
        self.network.model.size_requirements.get_padding.return_value = (0, 0)
        self.comfy = Mock()
        self.comfy.model_management.is_oom.side_effect = lambda e: str(e) == "oom"

    def render(self, images):
        with patch.dict(sys.modules, {"comfy": self.comfy}):
            return self.network.render(images, "sprites", False)

    def test_require_the_named_model(self):
        with self.assertRaises(ValueError):
            Network("arbitrary")
        with tempfile.TemporaryDirectory() as work:
            for name in MODELS:
                with self.assertRaises(FileNotFoundError) as failure:
                    Network(name, models=Path(work))
                self.assertIn(MODELS[name], str(failure.exception))

    def test_explicit_and_discovered_comfyui_installations(self):
        with (
            tempfile.TemporaryDirectory() as work,
            patch.dict(os.environ, {}, clear=True),
        ):
            folder = Path(work).resolve()
            checkout = folder / "local model loader"
            models = checkout / "models/upscale_models"
            models.mkdir(parents=True)
            (models / MODELS["anime"]).touch()
            os.environ["COMFYUI"] = str(checkout)
            self.assertEqual(model_paths(), (checkout, models))
            os.environ["UPSCALE_MODELS"] = str(folder / "overrides")
            self.assertEqual(model_paths(), (checkout, folder / "overrides"))
            self.assertEqual(model_paths(folder, models), (folder, models))
            python = checkout / ".venv/bin/python"
            python.parent.mkdir(parents=True)
            python.symlink_to(sys.executable)
            self.assertEqual(model_python(checkout), str(python))

    def test_batch_keys_survive_mixed_sizes_and_memory_pressure(self):
        seen = []

        def infer(images):
            seen.append(len(images))
            if len(images) > 2:
                raise RuntimeError("oom")
            self.assertEqual(len({image.size for image in images}), 1)
            return images

        self.network._infer = infer
        images = {str(n): Image.new("RGB", (3, 5), (n, 0, 0)) for n in range(5)}
        images["tiny"] = Image.new("RGB", (1, 1))
        self.assertEqual(self.render(images), images)
        self.assertEqual(seen, [5, 2, 2, 1, 1])

    def test_padding_counts_toward_memory_budget(self):
        images = {str(n): Image.new("RGB", (1, 1)) for n in range(3)}
        self.network.model.size_requirements.get_padding.return_value = (255, 255)
        self.network._infer = Mock(side_effect=lambda part: part)
        self.render(images)
        self.assertEqual(self.network._infer.call_count, 2)

    def test_no_silent_fallback(self):
        with self.assertRaisesRegex(ValueError, "RGB"):
            self.render({"a": Image.new("RGBA", (4, 4))})
        image = Image.new("RGB", (16, 16))
        self.network._infer = Mock(side_effect=RuntimeError("broken"))
        with self.assertRaisesRegex(RuntimeError, "broken"):
            self.render({"a": image, "b": image})
        self.network._infer.side_effect = RuntimeError("oom")
        with self.assertRaisesRegex(RuntimeError, "oom"):
            self.render({"a": image})

    @unittest.skipUnless(
        os.getenv("BOF3_TEST_NETWORKS") == "1", "requires local models"
    )
    def test_graph_parity(self):
        import numpy as np
        import torch

        rng = np.random.default_rng(42)
        sizes = [(1, 1), (12, 2), (7, 9), (7, 9), (16, 16), (39, 61)]
        images = {
            str(i): Image.fromarray(rng.integers(0, 256, (h, w, 3), dtype=np.uint8))
            for i, (w, h) in enumerate(sizes)
        }
        for name in MODELS:
            with self.subTest(name=name), torch.inference_mode():
                network = Network(name)
                from comfy_extras.nodes_upscale_model import ImageUpscaleWithModel
                from nodes import ImageScaleBy

                actual = network.render(images, "sprites", False)
                for key, image in images.items():
                    pixels = torch.from_numpy(np.array(image))[None].float() / 255
                    result = ImageUpscaleWithModel.execute(network.model, pixels)
                    expected = result[0].cpu()
                    if network.model.scale == 2:
                        expected = ImageScaleBy().upscale(expected, "bicubic", 2)[0]
                    target = expected[0].clamp(0, 1).mul(255).byte().numpy()
                    diff = np.abs(np.asarray(actual[key], dtype=np.int16) - target)
                    self.assertLessEqual(diff.max(), 3)
                    self.assertLess(diff.mean(), 0.1)

    @unittest.skipUnless(
        os.getenv("BOF3_TEST_NETWORKS") == "1", "requires local models"
    )
    def test_world_recipe_matches_single_tile_comfy_nodes(self):
        import numpy as np
        import torch

        network = FaithfulWorld()
        from comfy_extras.nodes_upscale_model import ImageUpscaleWithModel
        from nodes import ImageScaleBy

        sizes = [(8, 24), (15, 16), (16, 16), (16, 16), (64, 32)]
        rng = np.random.default_rng(2026)
        images = {
            i: Image.fromarray(rng.integers(0, 256, (h, w, 3), dtype=np.uint8))
            for i, (w, h) in enumerate(sizes)
        }
        actual = network.render(images, "terrain", False)
        scale = ImageScaleBy().upscale
        for key, image in images.items():
            with self.subTest(key=key), torch.inference_mode():
                source = torch.from_numpy(np.array(image))[None].float() / 255
                nearest = scale(source, "nearest-exact", 4)[0]
                smooth = scale(source, "bicubic", 4)[0].clamp(0, 1)
                result = nearest.lerp(smooth, 0.70)
                if min(image.size) >= 16:
                    detail = ImageUpscaleWithModel.execute(network.model, source)[
                        0
                    ].cpu()
                    result += (detail - result).clamp(-0.1, 0.1) * 0.25
                target = (result[0].clamp(0, 1) * 255).round().byte().numpy()
                diff = np.abs(np.asarray(actual[key], np.int16) - target)
                self.assertLessEqual(diff.max(), 1 if min(image.size) >= 16 else 0)
                self.assertLess(diff.mean(), 0.05)
