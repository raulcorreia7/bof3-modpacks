"""Optional field captures remain a complete, separate Studio project."""

import hashlib
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from PIL import Image

from .. import launch, sources, styles
from ..project import extra
from .test_extend import capture


class FieldExtras(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        root = Path(temp.name)
        self.captures = root / "captures"
        self.captures.mkdir()
        self.source = capture(self.captures, 10)
        self.output = root / "studio"
        digest = hashlib.sha256(self.source.stem.encode()).hexdigest()
        self.enterContext(patch.object(extra, "EXTRA_DIGEST", digest))

    def test_portable_previews_and_independent_edition(self):
        faithful, revamp = extra.build(self.captures, self.output)
        self.assertEqual(styles.installed(self.output), ["faithful", "revamp"])
        key = self.source.stem
        local = sources.load_sources(self.output / "sources.json")[key]
        self.assertTrue(local.is_relative_to(self.output))
        self.assertFalse(local.samefile(self.source))
        self.assertEqual(local.read_bytes(), self.source.read_bytes())
        original = self.output / "originals" / faithful.stem / f"{key}.png"
        with Image.open(original) as image:
            self.assertEqual((image.mode, image.size), ("RGBA", (8, 8)))
        for edition, pack in (("faithful", faithful), ("revamp", revamp)):
            self.assertEqual(pack.name, f"{edition}-fieldextras-01.pk4")
            ids = launch.select(pack.parent, "4x", ["fieldextras"], edition)
            self.assertCountEqual(ids, [f"{edition}-4x", pack.stem])
            preview = pack.parent.parent / "upscaled" / pack.stem / f"{key}.png"
            with Image.open(preview) as image:
                self.assertEqual((image.mode, image.size), ("RGBA", (32, 32)))

        separate = self.output.with_name("standalone")
        (single,) = extra.build(self.captures, separate, ("revamp",))
        self.assertEqual(styles.installed(separate), ["revamp"])
        self.assertEqual(single.read_bytes(), revamp.read_bytes())

    def test_existing_or_nested_project_is_refused(self):
        self.output.mkdir()
        sentinel = self.output / "sources.json"
        sentinel.write_text("existing work")
        with self.assertRaises(FileExistsError):
            extra.build(self.captures, self.output)
        self.assertEqual(sentinel.read_text(), "existing work")
        with self.assertRaisesRegex(ValueError, "separate"):
            extra.build(self.captures, self.captures / "nested")

    def test_unexpected_or_incomplete_captures_are_refused(self):
        with (
            patch.object(extra, "EXTRA_DIGEST", "other"),
            self.assertRaisesRegex(ValueError, "extra field captures"),
        ):
            extra.build(self.captures, self.output)
        sidecar = self.source.with_suffix(".json")
        sidecar.unlink()
        with self.assertRaisesRegex(ValueError, "Missing capture"):
            extra.build(self.captures, self.output)
        sidecar.symlink_to(self.source)
        with self.assertRaisesRegex(ValueError, "Unexpected capture"):
            extra.build(self.captures, self.output)
        self.assertFalse(self.output.exists())

    def test_failed_edition_keeps_captures_and_publishes_nothing(self):
        before = self.source.read_bytes()
        with (
            patch.object(
                extra.revamp, "build_edition", side_effect=RuntimeError("model")
            ),
            self.assertRaisesRegex(RuntimeError, "model"),
        ):
            extra.build(self.captures, self.output)
        self.assertEqual(self.source.read_bytes(), before)
        self.assertFalse(self.output.exists())
