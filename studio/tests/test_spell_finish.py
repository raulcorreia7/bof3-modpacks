"""Protect Revamp's additive Inferno treatment and original render key."""

import hashlib
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import numpy as np
from PIL import Image

from .. import textures
from ..processing.treatment import revamp
from ..rendering import spell_finish


class InfernoTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.output = self.root / "build"
        self.path = (
            self.root / "originals/faithful-spells-01" / f"{spell_finish.INFERNO}.png"
        )
        self.path.parent.mkdir(parents=True)
        self.source = Image.new("RGBA", (130, 192), (248, 192, 96, 255))
        self.source.save(self.path)

    def test_only_the_lower_seam_fades(self):
        image = spell_finish.finish(self.source)
        self.assertEqual(image.mode, "RGB")
        self.assertEqual(image.size, (520, 768))
        before = np.asarray(revamp(self.source, "spells"))
        after = np.asarray(image)
        np.testing.assert_array_equal(before[: 174 * 4], after[: 174 * 4])
        self.assertTrue(np.all(np.diff(after.astype(int), axis=0) <= 0))
        self.assertEqual(after[181 * 4 + 2, 0].tolist(), [124, 96, 48])
        self.assertFalse(after[189 * 4 :].any())

    def test_regeneration_starts_from_original_and_emits_only_the_render_layer(self):
        pixels = hashlib.sha256(self.source.tobytes()).hexdigest()
        with patch.object(spell_finish, "SOURCE", pixels):
            target = spell_finish.generate(self.root, self.output)
            self.assertEqual(target, self.output / "edits" / self.path.name)
            first = target.read_bytes()
            target.write_bytes(b"stale edit")
            spell_finish.generate(self.root, self.output)
            self.assertEqual(target.read_bytes(), first)
        self.assertEqual(list(self.output.rglob("*.png")), [target])
        self.assertEqual(
            textures.edit_png(target, layer="render", optimize=False), first
        )

    def test_changed_original_fails_before_emitting_an_edit(self):
        with self.assertRaisesRegex(ValueError, "source pixels"):
            spell_finish.generate(self.root, self.output)
        self.assertFalse(self.output.exists())
