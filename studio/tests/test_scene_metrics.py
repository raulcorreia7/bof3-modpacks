"""Tests for scene comparison metrics."""

import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from PIL import Image

from ..rendering import frames
from ..scenes import compare


class SceneMetrics(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)

    def write(self, name, mode, pixels):
        image = Image.new(mode, (len(pixels), 1))
        if mode == "P":
            image.putpalette([0, 0, 0, 255, 255, 255] + [0] * 762)
        image.putdata(pixels)
        path = self.root / name
        image.save(path)
        return path

    def test_percentage_rounding_and_max_channel_delta(self):
        first = self.write("a.png", "RGB", [(0, 0, 0)] * 5 + [(60, 20, 30)])
        second = self.write("b.png", "RGB", [(0, 0, 0)] * 5 + [(210, 20, 230)])
        self.assertEqual(compare(first, second), (16.6667, 200, False))

    def test_modes_convert_to_rgb_and_black_target(self):
        cases = {
            "RGB": ([(0, 0, 0), (255, 255, 255)], [(0, 0, 0), (0, 0, 0)]),
            "RGBA": ([(0, 0, 0, 255), (255, 255, 255, 255)], [(0, 0, 0, 0)] * 2),
            "L": ([0, 255], [0, 0]),
            "LA": ([(0, 255), (255, 255)], [(0, 0), (0, 0)]),
            "P": ([0, 1], [0, 0]),
        }
        for mode, (left, right) in cases.items():
            with self.subTest(mode=mode):
                first = self.write(f"{mode}-a.png", mode, left)
                second = self.write(f"{mode}-b.png", mode, right)
                self.assertEqual(compare(first, second), (50.0, 255, True))

    def test_alpha_differences_are_ignored(self):
        left = self.write("a.png", "RGBA", [(10, 20, 30, 255)])
        right = self.write("b.png", "RGBA", [(10, 20, 30, 0)])
        self.assertEqual(compare(left, right), (0.0, 0, False))

    def test_rejects_different_dimensions(self):
        first = self.write("a.png", "L", [0])
        second = self.write("b.png", "L", [0, 0])
        with self.assertRaisesRegex(ValueError, "Different sizes"):
            compare(first, second)


class SharedControl(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.group = self.root / "scenes"
        self.sources = {}
        for name, color in (("plain", "black"), ("sharp", "red"), ("rework", "blue")):
            path = self.root / f"{name}.png"
            Image.new("RGB", (4, 2), color).save(path)
            self.sources[name] = path

    def publish(self):
        return frames.stage_group(self.group, 42, self.sources, "plain")

    def snapshot(self):
        return {f.name: f.read_bytes() for f in self.group.iterdir()}

    def test_reuse_requires_verified_inputs_and_outputs(self):
        original = self.publish()
        previous = self.snapshot()
        with patch.object(frames, "pixels", side_effect=AssertionError):
            self.assertEqual(self.publish(), original)
        self.assertEqual(self.snapshot(), previous)
        Image.new("RGB", (4, 2), "black").save(self.sources["sharp"])
        with patch.object(frames, "metrics", wraps=frames.metrics) as compare:
            self.assertEqual(self.publish()["sharp"], (0, 0, True))
            self.assertEqual(compare.call_count, 1)
        Image.new("RGB", (4, 2), "blue").save(self.sources["plain"])
        with patch.object(frames, "metrics", wraps=frames.metrics) as compare:
            result = self.publish()
            self.assertEqual(compare.call_count, 2)
        self.assertEqual(result["rework"], (0, 0, False))
        self.assertEqual(result["sharp"], (100, 255, True))

    def test_repair_deleted_preview_without_overwriting_edits(self):
        self.publish()
        expected = self.snapshot()
        output = self.group / "sharp.png"
        output.unlink()
        self.publish()
        self.assertEqual(self.snapshot(), expected)
        output.write_bytes(b"edited")
        Image.new("RGB", (4, 2), "orange").save(self.sources["plain"])
        previous = self.snapshot()
        with self.assertRaises(FileExistsError):
            self.publish()
        self.assertEqual(self.snapshot(), previous)

    def test_failure_retains_all_previews_and_receipt(self):
        self.publish()
        previous = self.snapshot()
        Image.new("RGB", (4, 2), "orange").save(self.sources["plain"])
        Image.new("RGB", (8, 2), "red").save(self.sources["rework"])
        with self.assertRaisesRegex(ValueError, "Different sizes"):
            self.publish()
        self.assertEqual(self.snapshot(), previous)

    def test_corrupt_cached_metrics_are_never_published(self):
        self.publish()
        receipt = self.group / ".frames-42.json"
        records = json.loads(receipt.read_bytes())
        records["frames"]["sharp"]["metrics"][1] = 128
        receipt.write_text(json.dumps(records))
        with self.assertRaisesRegex(ValueError, "Invalid frame receipt"):
            self.publish()

    def test_native_transform_is_part_of_the_signature(self):
        source = self.root / "native.png"
        Image.new("RGB", (320, 240), "green").save(source)
        frames.stage_group(self.group, 5, {"a": source}, "a")
        frames.stage_group(self.group, 5, {"a": source}, "a", {"a"})
        with Image.open(self.group / "a.png") as control:
            self.assertEqual(control.size, (1280, 960))

    def test_unmanaged_and_linked_previews_are_preserved(self):
        self.group.mkdir()
        target = self.group / "sharp.png"
        target.write_bytes(b"private")
        with self.assertRaises(FileExistsError):
            self.publish()
        target.unlink()
        target.symlink_to(self.sources["sharp"])
        with self.assertRaisesRegex(ValueError, "local capture"):
            self.publish()
        self.assertTrue(target.is_symlink())
