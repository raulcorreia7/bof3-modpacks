"""Showcase availability never depends on old viewer scripts or project-supplied paths."""

import json
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

from .. import showcase


class ShowcaseResources(unittest.TestCase):
    def setUp(self):
        directory = TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name) / "project"
        self.root.mkdir()

    def test_partial_project_lists_only_the_existing_files_once(self):
        self.assertEqual(list(showcase.resources(self.root)), [])
        capture = "scenes/story/original-44600.png"
        path = self.root / capture
        path.parent.mkdir(parents=True)
        path.touch()
        (self.root / "scenes/story/other.png").touch()
        self.assertEqual(list(showcase.resources(self.root)), [capture])

    def test_ignores_linked_directories(self):
        external = self.root.parent / "other"
        external.mkdir()
        (external / "original-3500.png").touch()
        (self.root / "scenes").mkdir()
        try:
            (self.root / "scenes/story").symlink_to(external, target_is_directory=True)
        except OSError as error:
            self.skipTest(str(error))
        self.assertEqual(list(showcase.resources(self.root)), [])

    def test_rejects_non_asset_paths(self):
        spec = json.loads(showcase._MANIFEST.read_bytes())
        path = self.root / "invalid.json"
        with patch.object(showcase, "_MANIFEST", path):
            for name in (
                "scenes/../private.png",
                "/audio/music/test.wav",
                "disc/dump.png",
            ):
                spec["recording"] = name
                path.write_text(json.dumps(spec))
                with self.assertRaises(ValueError):
                    list(showcase.resources(self.root))
