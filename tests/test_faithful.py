# SPDX-License-Identifier: LicenseRef-MITNC-1.0
"""Verify texture groups without game data or a ComfyUI installation."""

import json
import sys
import tempfile
import tomllib
import unittest
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from faithful import catalog, collect, existing_keys, pack_group
from texture_pack import write_rgb_png
from tools.routes import capture_env, checked_report


class CaptureTest(unittest.TestCase):
    def test_capture_isolation_and_failed_replay(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder).resolve()
            env = capture_env(root)
            self.assertEqual(env["BOF3_SAVE_DIR"], str(root / "saves"))
            self.assertEqual(env["SDL_VIDEO_DRIVER"], "offscreen")
            self.assertEqual(env["SDL_AUDIO_DRIVER"], "dummy")
            report = {"reason": "frames reached", "status": 0}
            (root / "report.json").write_text(json.dumps(report))
            self.assertEqual(checked_report(root), report)
            (root / "log.txt").write_text("route failed at line 134")
            with self.assertRaisesRegex(ValueError, "route failed"):
                checked_report(root)


class FaithfulTest(unittest.TestCase):
    def test_keys_and_first_group_ownership(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            key = "1x1-4d25767f9dce13f5"
            capture = root / f"{key}.bin"
            capture.write_bytes(bytes(4))
            info = {
                "id": key,
                "width": 1,
                "height": 1,
                "page_x": 320,
                "page_y": 0,
                "bpp": 0,
            }
            meta = capture.with_suffix(".json")
            meta.write_text(json.dumps(info))
            groups = [("woods", root), ("town", root)]
            self.assertEqual(collect(groups), {key: ("woods", capture)})
            meta.write_text(json.dumps({**info, "page_x": 960}))
            self.assertEqual(collect(groups), {key: ("lettering", capture)})
            capture.write_bytes(b"oops")
            with self.assertRaisesRegex(ValueError, "Capture mismatch"):
                collect(groups)

    def test_parts_have_disjoint_keys_and_no_profile(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            paths = [root / f"1x1-{n:016x}.png" for n in range(901)]
            for path in paths:
                write_rgb_png(path, 4, 4, bytes(48))
            pack_group(root, "town", paths)
            catalog(root)
            records = json.loads((root / "catalog.json").read_text())["packs"]
            self.assertEqual(len(records), 2)
            self.assertEqual(existing_keys(root), {p.stem for p in paths})
            self.assertEqual(sum(len(p["textures"]) for p in records), 901)
            seen = set()
            parts = sorted(root.glob("*.zip"))
            self.assertEqual(len(parts), 2)
            # Legacy .pk4 archive remains readable by existing_keys and catalog.
            legacy = parts[0].with_suffix(".pk4")
            parts[0].rename(legacy)
            self.assertEqual(existing_keys(root), {p.stem for p in paths})
            legacy.rename(parts[0])
            for part in parts:
                with zipfile.ZipFile(part) as archive:
                    manifest = tomllib.loads(archive.read("mod.toml").decode())
                    self.assertEqual(manifest["id"], part.stem)
                    self.assertTrue(manifest["textures"])
                    self.assertNotIn("profile", manifest)
                    entries = set(archive.namelist()) - {"mod.toml"}
                    self.assertTrue(seen.isdisjoint(entries))
                    seen.update(entries)
            self.assertEqual(seen, {f"media/render/{p.name}" for p in paths})


if __name__ == "__main__":
    unittest.main()
