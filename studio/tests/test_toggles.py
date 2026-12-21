"""Small deterministic tests for the live Enhanced comparison sweep."""

import json
import tempfile
import unittest
from pathlib import Path

from PIL import Image

from ..rendering.toggles import (
    SCENES,
    BlankFrame,
    comparisons,
    digest,
    measure,
    publish,
    publish_frames,
    rows,
    snapshot,
    store_frame,
)


class ToggleTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)

    def test_matched_controls(self):
        seen = set()
        for info, left, right in comparisons():
            group, field, before, after, _ = info
            route, art, options = right
            self.assertEqual(left[0], route)
            self.assertNotEqual(before, after)
            if group == "Art":
                self.assertEqual((left[1], art), (False, True))
                self.assertEqual(left[2], options)
            else:
                self.assertEqual(left[1], art)
                self.assertEqual(left[2].get(field, before), before)
                self.assertEqual(options, {**left[2], field: after})
            if group in ("Output", "Presets") or field == "aa_mode":
                self.assertEqual(options["size"], "1600x900")
            seen.add((field, art, route))
        for art in (True, False):
            for route in ("tour", "story"):
                self.assertIn(("radiance_cascades", art, route), seen)
                self.assertIn(("present_shader", art, route), seen)
        self.assertIn(("motion_interpolation", True, "walk"), seen)

    def test_rgb_delta_and_mismatched_sizes(self):
        a = ("a.png", (2, 2))
        b = ("b.png", (2, 2))
        image = Image.new("RGB", a[1], (100, 100, 100))
        image.save(self.root / a[0])
        image.putpixel((0, 0), (90, 50, 201))
        image.save(self.root / b[0])
        self.assertEqual(measure(self.root, a, a), (0, 0, "identical"))
        self.assertEqual(measure(self.root, a, b), (25, 101, "changed"))
        self.assertEqual(
            measure(self.root, a, ("c.png", (4, 4))), (None, None, "resized")
        )

    def test_black_frame_and_presentation_guard(self):
        images = self.root / "images"
        images.mkdir()
        shot = self.root / "shot-2500.png"
        Image.new("RGB", (4, 3)).save(shot)
        with self.assertRaises(BlankFrame):
            store_frame(self.root, self.root, 2500, None)
        Image.new("RGB", (4, 3), "white").save(shot)
        with self.assertRaisesRegex(ValueError, "presentation size"):
            store_frame(self.root, self.root, 2500, "4x4")
        self.assertEqual(list(images.iterdir()), [])
        path, size = store_frame(self.root, self.root, 2500, "4x3")
        self.assertEqual(size, (4, 3))
        self.assertEqual(Path(path).stem, digest(self.root / path))

    def test_trace_and_index(self):
        info = ("Lighting", "soft_shadows", "off", "low", "")
        result = {
            "frames": {
                str(tick): ("images/sample.png", (3, 3)) for tick in SCENES["tour"]
            },
            "timeline": [{"image": "camp", "vblank": 2200}],
            "replacements": True,
            "log": ["private"],
        }

        def sample(other):
            return list(rows(self.root, info, "tour", True, result, other))

        with self.assertRaisesRegex(ValueError, "Unmatched"):
            sample(dict(result, timeline=[]))
        publish(self.root, sample(result))
        data = (self.root / "index.json").read_text().strip()
        self.assertFalse((self.root / "index.js").exists())
        self.assertEqual(
            data,
            json.dumps(json.loads(data), separators=(",", ":"), ensure_ascii=False),
        )
        self.assertNotIn("private", data)
        self.assertEqual(
            [row["tick"] for row in json.loads(data)["records"]], list(SCENES["tour"])
        )

    def test_partial_or_damaged_run_does_not_replace_published_frames(self):
        source = self.root / "toggles"
        dest = self.root / "site"
        (source / "images").mkdir(parents=True)
        path = self.root / "shot-1.png"
        Image.new("RGB", (4, 3), "skyblue").save(path)
        image, _ = store_frame(self.root, source, 1, "4x3")
        records = [{"left": image, "right": image}]
        publish(source, records, ["omitted"])
        publish_frames(source, dest)
        previous = (source / "index.json").read_bytes()
        self.assertEqual((dest / "index.json").read_bytes(), previous)
        (source / image).unlink()
        (source / image).write_bytes(b"damaged")
        with self.assertRaisesRegex(ValueError, "Incomplete"):
            publish_frames(source, dest)
        self.assertEqual((dest / "index.json").read_bytes(), previous)
        self.assertEqual(digest(dest / image), Path(image).stem)

    def test_unstable_stock_spell_is_not_compared(self):
        info = ("Art", "revamp", "off", "on", "")
        result = {
            "frames": {str(tick): ("image.png", (3, 3)) for tick in SCENES["story"]},
            "timeline": [{"image": "battle", "vblank": 6850}],
            "replacements": True,
        }
        original = dict(result, replacements=False)
        records = rows(self.root, info, "story", True, original, result)
        self.assertEqual([row["tick"] for row in records], [3500, 7000])

    def test_frozen_texture_subset(self):
        packs = self.root / "packs"
        packs.mkdir()
        (self.root / "mods").mkdir()
        path = packs / "revamp-icons-01.pk4"
        path.write_bytes(b"first")
        catalog = {
            "packs": [
                {"file": path.name, "textures": ["key"], "sha256": digest(path)},
                {"file": "profile.pk4", "textures": []},
            ]
        }
        (packs / "catalog.json").write_text(json.dumps(catalog))
        self.assertEqual(snapshot(self.root, packs, {"key"}), [path.stem])
        path.write_bytes(b"second")
        self.assertEqual(snapshot(self.root, packs, set()), [path.stem])
        copy = self.root / "mods" / path.name
        self.assertEqual(copy.read_bytes(), b"first")
        copy.write_bytes(b"bad")
        with self.assertRaisesRegex(ValueError, "mismatch"):
            snapshot(self.root, packs, set())
