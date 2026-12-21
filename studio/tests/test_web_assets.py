"""Keep catalog-only actions and full browser refreshes on the same Rune bundle."""

import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from .. import app, app_catalog, audio, gallery, workflows
from ..project import indexes
from .test_app import compile_fixture


class EditorRefresh(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.compiler = self.enterContext(
            patch.object(app, "compile_app", side_effect=compile_fixture)
        )

    def refresh(self, module):
        with patch.object(sys, "argv", ["editor", str(self.root), "--web-only"]):
            module.main()

    def test_gallery_and_media_commands_publish_the_same_editor(self):
        with (
            patch.object(audio, "load_prepared", return_value={"audio": []}),
            patch.object(audio, "web") as catalog,
            patch.object(workflows, "publish") as graphs,
        ):
            for tool in gallery, audio, workflows:
                self.refresh(tool)
                self.assertEqual((self.root / "app/studio_bg.wasm").read_text(), "web")
                self.assertFalse((self.root / "index.html").exists())
            graphs.assert_called_once_with(self.root / "workflows", self.root)
            catalog.assert_called_once_with(self.root, {"audio": []}, {})
        self.assertEqual(self.compiler.call_count, 3)

    def test_failed_build_preserves_the_prior_watched_application(self):
        target = app.install(self.root, "web-dev", watch=True)
        version = (target / "revision.json").read_bytes()
        self.compiler.side_effect = FileNotFoundError("missing compiler")
        with self.assertRaisesRegex(FileNotFoundError, "missing compiler"):
            self.refresh(gallery)
        self.assertEqual((target / "revision.json").read_bytes(), version)
        self.assertEqual((target / "studio_bg.wasm").read_text(), "web-dev")
        self.compiler.side_effect = compile_fixture
        self.refresh(gallery)
        self.assertNotEqual((target / "revision.json").read_bytes(), version)


class PublishedCatalogs(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.folder = self.root / "data"
        self.catalog = self.root / "app/catalog"

    def test_publish_exact_json_and_refuse_changed_data_even_with_a_stale_wrapper(self):
        indexes.publish_catalog(self.folder, {"tables": []})
        source = self.folder / "index.json"
        self.assertFalse((self.folder / "index.js").exists())
        self.assertEqual(indexes.published(self.folder), source.read_bytes())
        app_catalog.publish(self.root, self.catalog)
        self.assertEqual(
            (self.catalog / "data/index.json").read_bytes(), source.read_bytes()
        )
        source.write_bytes(b'{"private":true}')
        (self.folder / "index.js").write_bytes(
            b"window.gameData=" + source.read_bytes() + b";\n"
        )
        self.assertIsNone(indexes.published(self.folder))
        self.assertFalse((self.root / "app/revision.json").exists())

    def test_broken_or_linked_stamp_never_publishes(self):
        indexes.publish_catalog(self.folder, {"tables": [1]})
        stamp = self.folder / "index.sha256"
        protected = self.root / "unrelated"
        stamp.rename(protected)
        stamp.symlink_to(protected)
        self.assertIsNone(indexes.published(self.folder))
        with self.assertRaises(ValueError):
            indexes.publish_catalog(self.folder, {"tables": [2]})
        self.assertEqual(
            json.loads((self.folder / "index.json").read_bytes()), {"tables": [1]}
        )
        protected.unlink()
        self.assertIsNone(indexes.published(self.folder))

    def test_failed_rebuild_preserves_the_published_catalog(self):
        indexes.publish_catalog(self.folder, {"tables": [1]})
        previous = indexes.published(self.folder)
        with self.assertRaises(ValueError):
            indexes.publish_catalog(self.folder, {"malformed": float("nan")})
        self.assertEqual(indexes.published(self.folder), previous)
