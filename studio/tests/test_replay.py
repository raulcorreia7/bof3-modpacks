"""Check profile selections and replay isolation without a game disc."""

import json
import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from faithful import catalog
from pack_writer import write_pack

from .. import paths, replay


class ReplayTest(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)

    def test_default_and_explicit_profiles(self):
        self.assertNotIn("--profile", replay.command("revamp", None, []))
        for mode in ("4x", "balanced", "radiant"):
            cmd = replay.command("faithful", mode, ["--headless"])
            self.assertEqual(cmd[-4:], ["--profile", mode, "--", "--headless"])

    def test_control_only_enables_display(self):
        disc = self.root / "decomp/inputs/external/example-USA.cue"
        disc.parent.mkdir(parents=True)
        disc.touch()
        packs = self.root / "bof3-studio/editions/faithful/packs"
        packs.mkdir(parents=True)
        write_pack(
            packs / "faithful-4x.pk4",
            {
                "mod.toml": b'id = "faithful-4x"\napi_version = 1\nprofile = "profile.toml"\n',
                "profile.toml": b'[display.rendering]\ntexture_scale = "4x"\ntexture_policy = "all"\n',
            },
        )
        catalog(packs)
        with (
            patch.object(paths, "MODS_DIR", self.root / "other-name"),
            patch.dict(os.environ, {}, clear=True),
            patch.object(Path, "home", return_value=self.root),
        ):
            cmd = replay.command("faithful", "control", ["--headless"])
        self.assertEqual(cmd.count("--mod"), 1)
        self.assertEqual(cmd[cmd.index("--mod") + 1], "faithful-4x")
        self.assertEqual(cmd[-1], disc)

    def test_rejects_mixed_frames_and_textured_control(self):
        (self.root / "report.json").write_text(
            json.dumps({"images": [{"image": "emi/world00/area029/03"}]})
        )
        for tick in replay.SHOTS.split(","):
            (self.root / f"shot-{tick}.png").touch()
        log = self.root / "log.txt"
        log.write_text(
            "ERROR input route failed at line 134\nframes reached after 62000 VBlanks"
        )
        with self.assertRaisesRegex(RuntimeError, "line 134"):
            replay.validate(self.root, False)
        log.write_text("Using replacement texture")
        replay.validate(self.root, False)
        with self.assertRaisesRegex(RuntimeError, "control"):
            replay.validate(self.root, True)
        (self.root / "shot-789.png").touch()
        with self.assertRaisesRegex(RuntimeError, "frames"):
            replay.validate(self.root, False)
