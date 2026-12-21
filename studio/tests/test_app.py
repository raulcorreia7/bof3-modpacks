"""Whole-app and data-only publication share a recoverable reload boundary."""

import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from studio import app, watch
from studio.project import config


def compile_fixture(output, profile):
    (output / "index.html").write_text('<body data-revision="">Studio</body>')
    (output / "studio_bg.wasm").write_text(profile)


class Application(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.bundle = self.root / "app"
        self.compiler = self.enterContext(
            patch.object(app, "compile_app", side_effect=compile_fixture)
        )

    def revision(self, state="ready"):
        status = json.loads((self.bundle / "revision.json").read_bytes())
        key = (self.bundle / app.MARKER).read_text()
        self.assertTrue(app.valid_revision(key))
        self.assertEqual(status, {"id": key, "state": state})
        self.assertIn(
            f'data-revision="{key}"', (self.bundle / "index.html").read_text()
        )
        return key

    def test_watch_empty_project_then_publish_data_without_recompiling(self):
        config.save(self.root, config.initial("Test library"))
        initial = watch.snapshot(watch.catalogs(self.root))
        app.install(self.root, "web-dev", watch=True)
        first = self.revision()
        wasm = self.bundle / "studio_bg.wasm"
        fingerprint = wasm.stat()
        self.assertEqual(wasm.read_text(), "web-dev")
        (self.root / "data").mkdir()
        (self.root / "data/index.json").write_text('{"table":1}\n')
        (self.root / "data/index.js").write_text('window.gameData={"table":1};\n')
        self.assertNotEqual(initial, watch.snapshot(watch.catalogs(self.root)))
        app.install(self.root, catalog_only=True)
        self.assertNotEqual(self.revision(), first)
        self.assertEqual(fingerprint.st_ino, wasm.stat().st_ino)
        self.assertEqual(fingerprint.st_mtime_ns, wasm.stat().st_mtime_ns)
        self.compiler.assert_called_once()
        data = (self.bundle / "catalog/data/index.json").read_bytes()
        self.assertEqual(data, b'{"table":1}\n')
        self.assertEqual(
            json.loads((self.bundle / "catalog/files.json").read_bytes())["project"][
                "name"
            ],
            "Test library",
        )

    def test_duplicate_build_and_failed_refresh_preserve_the_editor(self):
        app.install(self.root, watch=True)
        first = self.revision()
        app.install(self.root, watch=True)
        self.assertEqual(self.revision(), first)
        before = (self.bundle / "catalog/files.json").read_bytes()
        with patch.object(
            app.app_catalog, "publish", side_effect=ValueError("incomplete catalog")
        ):
            self.assertFalse(watch.rebuild(self.root, "web-dev", catalog_only=True))
        self.assertEqual(self.revision("failed"), first)
        self.assertEqual(before, (self.bundle / "catalog/files.json").read_bytes())
        self.compiler.side_effect = OSError("compiler unavailable")
        self.assertFalse(watch.rebuild(self.root, "web-dev"))
        self.assertEqual(self.revision("failed"), first)
        self.assertEqual((self.bundle / "studio_bg.wasm").read_text(), "web")
        self.compiler.side_effect = compile_fixture
        self.assertTrue(watch.rebuild(self.root, "web-dev"))
        self.assertNotEqual(self.revision(), first)

    def test_watch_does_not_reload_twice_after_cli_publication(self):
        manifest = config.initial("Library")
        config.save(self.root, manifest)
        calls = 0
        published = []

        def wait(_):
            nonlocal calls
            calls += 1
            if calls == 1:
                config.save(self.root, {**manifest, "name": "Renamed"})
                app.install(self.root, catalog_only=True)
                published.append(self.revision())
            return calls > 2

        with patch("threading.Event") as stop:
            stop.wait.side_effect = wait
            prewarmed = []
            watch.run(self.root, stop, on_build=prewarmed.append)
        self.assertEqual(prewarmed, [self.root])
        self.assertEqual(self.revision(), published[0])
        self.compiler.assert_called_once()

    def test_refresh_without_watch_never_enables_a_polling_loop(self):
        app.install(self.root)
        app.install(self.root, catalog_only=True)
        self.compiler.assert_called_once()
        self.assertFalse((self.bundle / "revision.json").exists())
        self.assertIn('data-revision=""', (self.bundle / "index.html").read_text())

    def test_catalog_cannot_follow_a_linked_page(self):
        app.install(self.root, watch=True)
        page = self.bundle / "index.html"
        old = page.rename(self.root / "backup")
        page.symlink_to(old)
        with self.assertRaises(ValueError):
            app.install(self.root, catalog_only=True)
        self.assertTrue(page.is_symlink())
        self.assertTrue(old.is_file())
