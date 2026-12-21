"""Exercise the same 1× path as the engine check without a retail disc."""

import argparse
import contextlib
import io
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from PIL import Image

from .. import scenes
from ..rendering import field_checks as checks


class FieldChecks(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.seed = self.root / "seed"
        self.seed.mkdir()
        self.pack = self.root / "Edited timing.pk4"
        self.pack.write_bytes(b"fixture")
        self.parser = argparse.ArgumentParser()
        checks.options(self.parser)
        self.parser.set_defaults(
            only=None,
            discover=False,
            modes=None,
            binary=self.root / "game",
            root=self.root,
            disc=self.root / "disc",
            seed=self.seed,
            input=self.root / "route",
        )
        self.args = self.parser.parse_args(
            ["--test-pack", str(self.pack), "--area", "61"]
        )
        self.index = self.root / "scenes/index.json"

    def test_selection_rejects_mixed_modes_and_unreachable_ticks(self):
        checks.validate_options(self.parser, self.args)
        for override in [
            {"only": ["one"]},
            {"modes": ["plain"]},
            {"discover": True},
            {"test_pack": None},
            {"test_pack": None, "area": None, "json": True},
            {"test_pack": self.root},
            {"area": None},
            {"area": 200},
            {"camera": [-1, 0, 2500]},
            {"camera": [12, 12, 2200]},
        ]:
            args = argparse.Namespace(**(vars(self.args) | override))
            with (
                self.subTest(override=override),
                contextlib.redirect_stderr(io.StringIO()),
                self.assertRaises(SystemExit),
            ):
                checks.validate_options(self.parser, args)

    def simulate(self, command, **_kwargs):
        self.assertIn("video.look_preset=vanilla", command)
        self.assertEqual(command[command.index("--internal-res") + 1], "1")
        self.assertNotIn("--shot-present", command)
        changed = "--asset-pack" in command
        if changed:
            self.assertEqual(command[command.index("--asset-pack") + 1], self.pack)
        folder = command[command.index("--out") + 1]
        folder.mkdir()
        tick = int(command[command.index("--shot") + 1])
        log = f"mounted 1 assets ({'a' * 64})" if changed else ""
        (folder / "log.txt").write_text(log)
        data = {
            "reason": "frames reached",
            "artifacts": {"shots": [{"vblank": tick}]},
            "images": [{"image": "emi/world01/area061/03", "vblank": tick - 100}],
        }
        (folder / "report.json").write_text(json.dumps(data))
        frame = Image.new("RGB", (320, 240), "blue")
        if changed:
            frame.putpixel((10, 20), (255, 0, 0))
        frame.save(folder / f"shot-{tick}.png")

    def test_two_cameras_survive_repeat_and_stock_gallery_refresh(self):
        with (
            patch(
                "studio.rendering.fields.subprocess.run", side_effect=self.simulate
            ) as run,
            contextlib.redirect_stdout(io.StringIO()),
        ):
            checks.check(self.args)
            checks.check(self.args)
            self.args.camera = [10, 20, 2500]
            checks.check(self.args)
            # A stationary actor can produce the same two images at different
            # instants. All three custom links must still select the right check.
            self.args.camera = [10, 20, 2580]
            checks.check(self.args)
            self.args.camera = [11, 20, 2580]
            checks.check(self.args)
            self.assertEqual(run.call_count, 10)
        rows = json.loads(self.index.read_bytes())
        self.assertEqual([row[2] for row in rows], [2920, 2500, 2580, 2580])
        self.assertEqual(len({Path(row[7]).parent for row in rows}), 4)
        self.assertIn("Recorded route", rows[0][3])
        self.assertIn("Cell 11, 20", rows[-1][3])
        self.assertEqual(rows[0][:2], ["patch", "area061"])
        self.assertEqual(rows[0][4:7], [0.0013, 255, False])
        for row in rows:
            for path in row[7:]:
                with Image.open(self.root / path) as image:
                    self.assertEqual(image.size, (320, 240))
        stock = ["original", "area001", 0, "source", 0, 0, False, "x", "x"]
        self.assertEqual(scenes.catalog(self.root, [stock]), [stock, *rows])
        self.assertEqual(json.loads(self.index.read_bytes()), [stock, *rows])

    def test_json_returns_the_same_row_as_the_saved_gallery(self):
        self.args.json = True
        output = io.StringIO()
        with (
            patch("studio.rendering.fields.subprocess.run", side_effect=self.simulate),
            contextlib.redirect_stdout(output),
        ):
            checks.check(self.args)
            self.args.test_pack = self.pack.rename(self.root / "Another name.pk4")
            self.pack = self.args.test_pack
            checks.check(self.args)
        (saved,) = json.loads(self.index.read_bytes())
        self.assertEqual(
            list(map(json.loads, output.getvalue().splitlines())), [saved, saved]
        )

    def test_open_project_disc_takes_priority_unless_specified(self):
        self.args.disc.mkdir()
        (self.args.disc / "SLUS_004.22").touch()
        self.args.disc = None
        checks.configure(self.args)
        self.assertEqual(self.args.disc, self.root / "disc")
        self.args.disc = self.root / "alternate.cue"
        checks.configure(self.args)
        self.assertEqual(self.args.disc, self.root / "alternate.cue")

    def test_failed_or_unmounted_pack_cannot_publish(self):
        def fail(command, **kwargs):
            self.simulate(command, **kwargs)
            if "--asset-pack" in command:
                (command[command.index("--out") + 1] / "log.txt").write_text("")

        with (
            patch("studio.rendering.fields.subprocess.run", side_effect=fail),
            self.assertRaisesRegex(ValueError, "mount state"),
        ):
            checks.check(self.args)
        self.assertFalse(self.index.exists())

    def test_custom_check_never_replaces_unrecognized_catalogs(self):
        self.index.parent.mkdir()
        self.index.write_text('{"local":"edits"}')
        with self.assertRaisesRegex(ValueError, "Unexpected scene index"):
            scenes.catalog(self.root, [])
        self.assertEqual(self.index.read_text(), '{"local":"edits"}')
