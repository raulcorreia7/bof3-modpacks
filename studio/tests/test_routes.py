"""Verify route staging without a disc, a game build or the user's local inputs."""

import os
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

from ..rendering.routes import capture_env, ensure_route, route_error


class SharedRoutes(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        self.out = self.root / "build/routes"
        self.enterContext(patch("studio.rendering.routes.ROUTES", self.out))
        self.tool = self.enterContext(patch("studio.rendering.routes._route_tool"))
        self.tool.return_value = {
            "ROUTES_DIR": self.root,
            "load": lambda path: SimpleNamespace(flat=path.read_text()),
        }

    def test_capture_isolates_mod_preferences_and_keeps_shader_cache(self):
        names = (
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
            "BOF3_REPLAY_CONFIG_DIR",
            "BOF3_SAVE_DIR",
        )
        home = {name: "host" for name in names}
        with patch.dict(os.environ, {**home, "XDG_CACHE_HOME": "shared"}):
            first = capture_env(self.root / "one")
            second = capture_env(self.root / "two")
            for name in names:
                self.assertEqual(os.environ[name], "host")
                self.assertTrue(
                    Path(first[name]).is_relative_to(self.root.resolve() / "one")
                )
                self.assertNotEqual(first[name], second[name])
            self.assertEqual(first["XDG_CACHE_HOME"], "shared")
            self.assertEqual(first["SDL_VIDEO_DRIVER"], "offscreen")
            self.assertEqual(first["SDL_AUDIO_DRIVER"], "dummy")

    def test_completed_frame_count_cannot_hide_a_failed_route(self):
        failed = 'ERROR input [input_script.cpp:291] route failed at line 134 (step "Exit"): missing event'
        ok = "frames reached after 62000 VBlanks"
        report = {"reason": "frames reached", "status": 0}
        self.assertIsNone(route_error(ok, report))
        self.assertEqual(route_error(f"{failed}\n{ok}", report), failed)
        self.assertEqual(route_error(ok, dict(report, log_tail=[failed, ok])), failed)
        self.assertTrue(route_error(ok, dict(report, status=2)))
        self.assertTrue(route_error(ok, dict(report, counts={"low_read_sites": 1})))
        self.assertTrue(route_error(ok, dict(report, reason="disc unavailable")))
        self.assertTrue(route_error("Timeout waiting for image", report))

    def test_builds_missing_route_once_and_preserves_local_edits(self):
        (self.root / "save-and-load.txt").write_text("wait vblanks 60\n")
        generated = ensure_route("save-and-load")
        self.assertEqual(generated, self.out / "save-and-load.txt")
        self.assertEqual(generated.read_text(), "wait vblanks 60\n")
        generated.write_text("custom")
        self.assertEqual(ensure_route("save-and-load").read_text(), "custom")
        self.tool.assert_called_once()

    def test_field_scan_starts_before_movement(self):
        camp = self.root / "h3-start.txt"
        camp.write_text("wait vblanks 90\n")
        with self.assertRaisesRegex(ValueError, "Camp route has changed"):
            ensure_route("fields")
        self.assertFalse((self.out / "fields.txt").exists())
        camp.write_text("wait vblanks 90\nhold down left for 12\n")
        self.assertEqual(ensure_route("fields").read_text(), "wait vblanks 90\n")
        self.assertEqual(ensure_route("h3-start").read_text(), camp.read_text())

    def test_rejects_paths_and_extensions(self):
        for name in ("", "file.txt", "../file", "/file", "dir/file"):
            with self.subTest(name=name), self.assertRaises(ValueError):
                ensure_route(name)
        self.tool.assert_not_called()
