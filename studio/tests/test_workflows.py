"""Portable ComfyUI exports with no server, models or game files required."""

import json
import tempfile
import unittest
from io import BytesIO
from pathlib import Path
from zipfile import ZipFile

import numpy as np
from PIL import Image, PngImagePlugin

from .. import workflows


class ComfyExports(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.output = self.root / "workflows"
        self.key = "3x1-0123456789abcdef"
        self.original = self.root / "originals/faithful-menus-01" / (self.key + ".png")
        self.original.parent.mkdir(parents=True)
        image = Image.new("RGBA", (3, 1))
        image.putdata([(0, 255, 0, 0), (245, 0, 0, 255), (0, 0, 240, 128)])
        info = PngImagePlugin.PngInfo()
        info.add_text("comment", "editor metadata")
        image.save(self.original, pnginfo=info)
        self.metrics = {}
        for name in (*workflows.FILTERS, "model2", "model4"):
            (self.output / name).mkdir(parents=True)
            self.metrics[name] = {"menus": [self.original.name, 0.0]}
            if name.startswith("model"):
                nodes = {"2": {"inputs": {"model_name": name + ".safetensors"}}}
                if name == "model2":
                    nodes["4"] = {"inputs": {"scale_by": 2}}
                (self.output / (name + ".json")).write_text(json.dumps(nodes))

    def test_graph_inputs_and_portable_request(self):
        templates = workflows.export_workspaces(self.output, self.root, self.metrics)
        for name in self.metrics:
            with (
                self.subTest(method=name),
                ZipFile(self.output / name / "menus.comfy.zip") as archive,
            ):
                graph = json.loads(archive.read("workflow.api.json"))
                self.assertEqual(graph, templates[name])
                self.assertEqual(
                    json.loads(archive.read("prompt.json")), {"prompt": graph}
                )
                self.assertEqual(graph["1"]["inputs"]["image"], self.key + ".rgb.png")
                self.assertEqual(graph["6"]["inputs"]["image"], self.original.name)
                for node in ("1", "6"):
                    path = "input/" + graph[node]["inputs"]["image"]
                    self.assertEqual(
                        archive.read(path), (self.output / path).read_bytes()
                    )
                    with Image.open(BytesIO(archive.read(path))) as image:
                        self.assertNotIn("comment", image.info)
                        if node == "1":
                            self.assertEqual(image.getpixel((0, 0)), (245, 0, 0))
                            self.assertEqual(image.getpixel((2, 0)), (0, 0, 240))
                        else:
                            self.assertEqual(
                                image.getchannel("A").tobytes(), bytes([0, 255, 128])
                            )
                self.assertEqual(graph["7"]["inputs"]["mask"], ["6", 1])
                self.assertEqual(
                    graph["8"]["inputs"],
                    {
                        "image": ["7", 0],
                        "scale_by": 4,
                        "upscale_method": "nearest-exact",
                    },
                )
                self.assertEqual(graph["11"]["inputs"]["alpha"], ["10", 0])
                self.assertEqual(graph["5"]["class_type"], "PreviewImage")
                if name == "model4":
                    self.assertNotIn("4", graph)
                    self.assertEqual(graph["11"]["inputs"]["image"], ["3", 0])
                else:
                    self.assertEqual(
                        graph["4"]["inputs"]["scale_by"], 2 if name == "model2" else 4
                    )
                    self.assertEqual(graph["11"]["inputs"]["image"], ["4", 0])

    def test_refresh_from_standalone_copy(self):
        workflows.export_workspaces(self.output, self.root, self.metrics)
        before = {p: p.read_bytes() for p in self.output.rglob("*") if p.is_file()}
        workflows.export_workspaces(self.output, self.root / "empty", self.metrics)
        for path, data in before.items():
            self.assertEqual(path.read_bytes(), data, path)

    def test_reject_mismatch(self):
        self.metrics["model2"]["menus"][0] = "other.png"
        with self.assertRaisesRegex(ValueError, "Mismatched texture key"):
            workflows.export_workspaces(self.output, self.root, self.metrics)

    def test_reject_rgb_as_alpha_source(self):
        Image.new("RGB", (3, 1)).save(self.original)
        with self.assertRaisesRegex(ValueError, "native RGBA"):
            workflows.export_workspaces(self.output, self.root, self.metrics)

    def test_8_bit_alpha_round_trip(self):
        graph = workflows.graph("bicubic", None, 4, self.original.name)
        blend = graph["9"]["inputs"]
        self.assertEqual(blend["blend_mode"], "multiply")
        # ComfyUI inverts alpha on load and join, then truncates to bytes.
        a = np.arange(256, dtype=np.float32)
        m = 1 - a / 255
        f = blend["blend_factor"]
        corrected = (1 - f) * m + f * (m * m)
        np.testing.assert_array_equal(((1 - corrected) * 255).astype("uint8"), a)
