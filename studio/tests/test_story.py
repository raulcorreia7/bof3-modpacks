"""Small synthetic fixtures for the fresh-start story comparison."""

import json
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

from PIL import Image

from ..rendering import story


class Story(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.folder = self.root / story.MATRIX / "original"
        self.folder.mkdir(parents=True)
        self.trace = [{"vblank": 1, "image": "emi/world00/area029/13"}] * 29 + [
            {"vblank": 61623, "image": "emi/battle/batl_end/00"}
        ]
        report = {
            "reason": "frames reached",
            "vblanks": 62000,
            "status": 0,
            "counts": {"low_read_sites": 0, "no_native": 0},
            "images": self.trace,
            "artifacts": {"shots": [{"vblank": n} for n in story.TICKS]},
        }
        (self.folder / "report.json").write_text(json.dumps(report))
        (self.folder / "log.txt").write_text("frames reached after 62000 VBlanks")
        im = Image.new("RGB", (320, 240), "green")
        im.putpixel((0, 0), (255, 255, 255))
        for tick in story.TICKS:
            im.save(self.folder / f"shot-{tick}.png")

    def test_control_geometry_trace_and_log(self):
        self.assertEqual(story.validate(self.folder, "original", []), self.trace)
        with self.assertRaisesRegex(ValueError, "Invalid story screenshot"):
            story.validate(self.folder, "plain", [])
        with self.assertRaisesRegex(ValueError, "trace"):
            story.validate(self.folder, "original", [], self.trace[:-1])
        with (self.folder / "log.txt").open("a") as log:
            log.write("\nUsing replacement texture")
        with self.assertRaisesRegex(ValueError, "replacement"):
            story.validate(self.folder, "original", [])

    def test_story_rejects_failed_input_with_all_expected_frames(self):
        with (self.folder / "log.txt").open("a") as log:
            log.write("\nERROR input route failed at line 134")
        with self.assertRaisesRegex(ValueError, "line 134"):
            story.validate(self.folder, "original", [])

    def test_blank_or_missing_frame_and_resume(self):
        stamp = story.signature({"binary": "version"}, "original", {})
        story.save_proof(self.folder, stamp)
        self.assertTrue(story.current(self.folder, stamp))
        self.assertFalse(story.current(self.folder, {**stamp, "frames": 5}))
        first = self.folder / "shot-1000.png"
        Image.new("RGB", (320, 240)).save(first)
        self.assertFalse(story.current(self.folder, stamp))
        with self.assertRaisesRegex(ValueError, "Invalid story screenshot"):
            story.validate(self.folder, "original", [])
        first.unlink()
        with self.assertRaisesRegex(ValueError, "Unexpected story screenshots"):
            story.validate(self.folder, "original", [])

    def test_select_textures_only(self):
        packs = self.root / "editions/faithful/packs"
        packs.mkdir(parents=True)
        path = packs / "faithful-lettering-01.pk4"
        path.write_bytes(b"pack")
        rows = [
            {"file": path.name, "textures": ["key"], "sha256": story.digest(path)},
            {"file": "faithful-4x.pk4", "textures": []},
        ]
        (packs / "catalog.json").write_text(json.dumps({"packs": rows}))
        selected = story.texture_packs(self.root, "radiant")
        self.assertEqual(list(selected), [path])
        self.assertFalse(story.texture_packs(self.root, "modern"))
        with patch.object(story.subprocess, "run") as call:
            story.capture("game", "disc", "input", "radiant", selected, self.folder)
        command = call.call_args.args[0]
        self.assertIn("video.radiance_cascades=high", command)
        self.assertEqual(command[command.index("--mod") + 1], path.stem)
        self.assertNotIn("faithful-4x", command)
        self.assertFalse(Path(call.call_args.kwargs["env"]["XDG_CONFIG_HOME"]).exists())
        path.write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "Invalid story texture"):
            story.texture_packs(self.root, "radiant")

    def test_common_control_and_retail_timing(self):
        matrix = self.folder.parent
        for mode in ("plain", "faithful"):
            (matrix / mode).mkdir()
            Image.new("RGB", (1280, 960), "green").save(matrix / mode / "shot-1000.png")
        first = next(story.records(self.trace, ["plain", "original", "faithful"]))
        (matrix / "index.json").write_text(json.dumps([first]))
        retail = self.root / "original/matched"
        retail.mkdir(parents=True)
        (retail / "index.json").write_text(json.dumps([next(story.retail_index())[2]]))
        (retail / "shot-1000.png").write_bytes(
            (self.folder / "shot-1000.png").read_bytes()
        )
        rows = list(story.story_rows(self.root, self.root))
        self.assertEqual(
            [row[0] for row in rows], ["original", "plain", "sharp", "disc"]
        )
        self.assertEqual(rows[0][7], rows[0][8])
        self.assertEqual(rows[0][4:7], [0.0, 0, False])
        self.assertEqual(rows[1][8], "scenes/story/plain-1000.png")
        self.assertEqual(rows[1][7], "scenes/story/original-1000.png")
        self.assertEqual(rows[1][4:7], rows[2][4:7])
        self.assertEqual(rows[3][4:7], [0.0, 0, False])
        self.assertEqual(len({row[7] for row in rows}), 1)
        self.assertIn("retail frame 1046", rows[-1][3])
        self.assertIn("timing differs", rows[-1][3])
        self.assertGreater(rows[1][4], 0)
        with Image.open(self.root / rows[0][-1]) as enlarged:
            self.assertEqual(enlarged.size, (1280, 960))
            self.assertEqual(enlarged.getpixel((3, 3)), (255, 255, 255))
            self.assertEqual(enlarged.getpixel((4, 3)), (0, 128, 0))

    def test_retail_keys_keep_routes_separate(self):
        rows = list(story.retail_index())
        self.assertEqual(len(rows), 15)
        self.assertEqual(sum(kind == "bonus" for kind, _, _ in rows), 7)
        at_1500 = [(kind, row["frame"]) for kind, _, row in rows if row["shot"] == 1500]
        self.assertEqual(at_1500, [("matched", 1548), ("bonus", 1712)])
        bonus = self.root / "original/bonus"
        bonus.mkdir(parents=True)
        invalid = [row for kind, _, row in rows if kind == "bonus"]
        invalid[0]["enhanced"] = "toggles-work/camp/shot-6850.png"
        (bonus / "index.json").write_text(json.dumps(invalid))
        with self.assertRaisesRegex(ValueError, "route or tick"):
            list(story.bonus_rows(self.root, self.root))

    def test_retail_export_rejects_other_fixture(self):
        (self.root / "fixture.mcr").write_bytes(b"other")
        target = self.root / "output"
        with self.assertRaisesRegex(ValueError, "fixture"):
            story.export_retail(self.root, target)
        self.assertFalse(target.exists())

    def test_skip_only_disjoint_additions(self):
        old = self.root / "old.pk4"
        fresh = self.root / "fresh.pk4"
        packs = {old: "a", fresh: "b"}
        stamp = story.signature({}, "faithful", {old: "a"})
        story.save_proof(self.folder, stamp)
        (self.root / "catalog.json").write_text(
            json.dumps(
                {
                    "packs": [
                        {"file": "old.pk4", "textures": ["used"]},
                        {"file": "fresh.pk4", "textures": ["bonus"]},
                    ]
                }
            )
        )
        self.assertEqual(story.prior_packs(self.folder, packs, {"used"}), {old: "a"})
        self.assertEqual(story.prior_packs(self.folder, packs, {"bonus"}), packs)
        self.assertEqual(story.prior_packs(self.folder, packs, None), packs)
        changed = story.prior_packs(
            self.folder, {old: "modified", fresh: "b"}, {"used"}
        )
        self.assertFalse(
            story.current(self.folder, story.signature({}, "faithful", changed))
        )

    def test_partial_legacy_matrix_falls_back_to_plain(self):
        matrix = self.folder.parent
        for mode in ("plain", "faithful"):
            (matrix / mode).mkdir()
            Image.new("RGB", (1280, 960), "green").save(matrix / mode / "shot-1000.png")
        first = next(story.records(self.trace, ["plain", "faithful"]))
        (matrix / "selection.json").write_text(json.dumps([first]))
        rows = list(story.story_rows(self.root, self.root, selection=True))
        self.assertEqual(len(rows), 1)
        self.assertEqual(rows[0][0], "sharp")
        self.assertEqual(rows[0][7], "scenes/story/plain-1000.png")
        self.assertEqual(rows[0][8], "scenes/story/sharp-1000.png")

    def test_original_settings_have_no_scaling_profile(self):
        self.assertEqual(
            story.settings("original"),
            ["--set", "video.look_preset=vanilla", "--internal-res", "1"],
        )
        self.assertEqual(story.texture_packs(self.root, "original"), {})
