"""Alternate field cameras must preserve the original draw and palette choices."""

import hashlib
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
from zipfile import ZipFile

from faithful import capture_info

from ..rendering import landmarks
from .test_extend import capture


def digest(keys):
    return hashlib.sha256("\n".join(sorted(keys)).encode()).hexdigest()


class LandmarkTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.seed = self.root / "seed"
        self.seed.mkdir()
        (self.seed / "card1.mcr").write_bytes(b"camp")
        self.script = self.root / "fields.txt"
        self.script.write_text("wait vblanks 60\n")
        self.dest = self.root / "landmarks"
        self.extra = self.root / "neighbors"
        self.existing = {capture(self.root, 1).stem}
        self.landmarks = {capture(self.root, color).stem for color in (2, 3)}
        self.neighbor = capture(self.root, 4).stem
        keys = self.landmarks | {self.neighbor}
        self.enterContext(patch.object(landmarks, "VIEWS", ({9: ((1, 2), (3, 4))},)))
        self.enterContext(patch.object(landmarks, "SURVEY_DIGEST", digest(keys)))
        self.enterContext(
            patch.object(landmarks, "LANDMARK_DIGEST", digest(self.landmarks))
        )
        self.enterContext(
            patch.object(landmarks, "EXTRA_ROWS", {sorted(keys).index(self.neighbor)})
        )
        self.enterContext(
            patch.object(landmarks.routes, "ensure_route", return_value=self.script)
        )
        self.enterContext(
            patch.object(landmarks.base, "replay", side_effect=self.replay)
        )

    def replay(self, binary, disc, work, script, frames, flags, *, camp, field, mods):
        self.assertEqual(script, self.script.read_text())
        self.assertEqual(camp, self.seed)
        self.assertEqual(flags, {"fast-cd-load"})
        dumps = work / "textures"
        dumps.mkdir()
        capture(dumps, 1)
        shared = capture(dumps, 2)
        if field["loaded"] == [9]:
            self.assertEqual(field["steps"], [[9, 1, 2], [9, 3, 4]])
            self.assertEqual(frames, 3180)
            self.assertFalse(mods)
            capture(dumps, 4)
            return dumps

        self.assertEqual(field, {"steps": [[5, 82, 7]], "loaded": [5]})
        self.assertEqual(frames, 7100)
        with ZipFile(mods[0]) as archive:
            script = archive.read("scripts/control.luau")
            self.assertIn(b"after(3900,", script)
            self.assertIn(b"after(5160,", script)
            self.assertEqual(script.count(b"game.field.warp(5,"), 8)
        # Repeated textures may be loaded from a different page after a warp.
        meta = dict(capture_info(shared), page_x=512)
        shared.with_suffix(".json").write_text(json.dumps(meta))
        capture(dumps, 3)
        return dumps

    def run_capture(self, extra=None):
        return landmarks.capture(
            self.root / "binary",
            self.root / "disc",
            self.seed,
            self.dest,
            self.existing,
            extra_directory=extra,
        )

    def test_keeps_first_match_and_exports_neighbors_separately(self):
        old = self.existing.copy()
        self.assertEqual(self.run_capture(self.extra), self.dest)
        self.assertEqual(self.existing, old)
        for folder, expected in (
            (self.dest, self.landmarks),
            (self.extra, {self.neighbor}),
        ):
            paths = list(folder.glob("*.bin"))
            self.assertEqual({p.stem for p in paths}, expected)
            self.assertEqual(len(list(folder.iterdir())), 2 * len(expected))
            for path in paths:
                self.assertEqual(capture_info(path)["page_x"], 0)

    def test_default_omits_neighbors(self):
        self.run_capture()
        self.assertEqual({p.stem for p in self.dest.glob("*.bin")}, self.landmarks)
        self.assertFalse(self.extra.exists())

    def test_rejects_changed_survey_or_selection_before_publication(self):
        for name in ("SURVEY_DIGEST", "LANDMARK_DIGEST"):
            with self.subTest(name=name), patch.object(landmarks, name, "changed"):
                with self.assertRaisesRegex(ValueError, "Unexpected USA"):
                    self.run_capture(self.extra)
                self.assertFalse(self.extra.exists())
                self.assertFalse(self.dest.exists())
