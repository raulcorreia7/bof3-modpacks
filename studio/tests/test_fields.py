"""Validate the field gallery and replay guards without running the game."""

import json
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

from PIL import Image

from faithful import catalog
from pack_writer import write_pack

from ..rendering.comparison import MODES, settings
from ..rendering.fields import (
    MATRIX,
    area_at,
    artifacts,
    camera_steps,
    choose,
    create_seed,
    field_at,
    field_rows,
    index_packs,
    inputs,
    records,
    replay,
    route_jobs,
    sweep,
    validate,
)

BASE = ("faithful", "revamp", "remaster", "hd", "rework")


class FieldComparison(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.folder = self.root / "field4x"
        self.folder.mkdir()
        self.images = [
            {"image": "emi/world03/area129/03", "vblank": 6080},
            {"image": "emi/world00/area030/04", "vblank": 6084},
            {"image": "emi/world00/area030/05", "vblank": 6084},
            {"image": "emi/world00/area012/13", "vblank": 6490},
        ]

    def test_area_ignores_shared_overlays_and_future_loads(self):
        self.assertEqual(area_at(self.images, 6280), "area129")
        self.assertEqual(field_at(self.images, 6280)[1], self.images[0]["image"])
        self.assertEqual(area_at(self.images, 6500), "area012")
        with self.assertRaises(ValueError):
            area_at(self.images, 6070)

    def test_choose_near_peak_per_area_grouped_by_route(self):
        plan = choose(
            {
                "area001": [(6, "a", 2500), (5.9, "b", 2500)],
                "area002": [(5, "b", 2920), (4, "b", 3340)],
                "area003": [(1, "b", 3760), (6, "c", 2500)],
            }
        )
        self.assertEqual(
            plan, {"b": {"area001": 2500, "area002": 2920}, "c": {"area003": 2500}}
        )

    def test_only_selected_rooms_use_revised_camera_cells(self):
        steps = [[74, 88, 22], [77, 65, 30], [78, 4, 5]]
        targets = {"area077": 2920, "area078": 3340}
        cells = {"area074": [37, 28], "area077": [120, 10]}
        updated = camera_steps(steps, targets, cells)
        self.assertEqual(updated, [steps[0], [77, 120, 10], steps[2]])
        self.assertEqual(steps[1], [77, 65, 30])
        self.assertEqual(camera_steps(updated, targets, cells), updated)

    def test_clean_build_reproduces_200_fields_without_legacy_captures(self):
        args = SimpleNamespace(validation=self.root, only=None, discover=False)
        jobs = route_jobs(args, self.root)
        self.assertEqual(len(jobs), 84)
        targets = [area for _, _, areas in jobs for area in areas]
        self.assertEqual(sorted(targets), [f"area{i:03}" for i in range(200)])
        for route, steps, areas in jobs:
            self.assertTrue(set(areas) <= {f"area{a:03}" for a, _, _ in steps}, route)
            self.assertEqual(len(areas), len(set(areas.values())), route)
        args.only = ["retry077", "town007"]
        self.assertCountEqual(
            route_jobs(args, self.root),
            [
                ("retry077", [[77, 120, 10]], {"area077": 2500}),
                ("town007", [[7, 20, 19]], {"area007": 2820}),
            ],
        )
        args.only = ["missing"]
        with self.assertRaisesRegex(ValueError, "Unknown field route"):
            route_jobs(args, self.root)

    def test_seed_retry_discards_an_unfinished_memory_card(self):
        args = SimpleNamespace(
            binary=self.root / "game",
            disc=self.root / "disc",
            input=self.root / "fields.txt",
        )
        seed = self.root / "seed"
        script = self.root / "save-and-load.txt"
        script.write_text("test")
        status = iter(["timeout", "frames reached"])

        def boot(command, *, env, **kwargs):
            self.assertIn(script, command)
            log = command[command.index("--out") + 1]
            log.mkdir()
            reason = next(status)
            (log / "report.json").write_text(json.dumps({"reason": reason}))
            (log / "log.txt").write_text(reason)
            (Path(env["BOF3_SAVE_DIR"]) / "card1.mcr").write_text(reason)

        with patch("studio.rendering.fields.subprocess.run", side_effect=boot):
            with self.assertRaisesRegex(ValueError, "Unfinished camp save"):
                create_seed(args, seed)
            self.assertFalse(seed.exists())
            saves = create_seed(args, seed)
            self.assertEqual((saves / "card1.mcr").read_text(), "frames reached")

    def test_validate_rejects_mismatched_traces_and_blank_shots(self):
        report = {
            "images": self.images,
            "reason": "frames reached",
            "artifacts": {"shots": [{"vblank": 6280}]},
        }
        (self.folder / "report.json").write_text(json.dumps(report))
        (self.folder / "log.txt").write_text("Using replacement texture")
        path = self.folder / "shot-6280.png"
        Image.new("RGB", (1280, 960), "red").save(path)
        areas = {"area129": 6280}
        self.assertEqual(validate(self.folder, areas, self.images), self.images)
        with self.assertRaisesRegex(ValueError, "Diverged"):
            validate(self.folder, areas, self.images[:-1])
        with self.assertRaisesRegex(ValueError, "Unexpected shots"):
            validate(self.folder, {"area129": 6281}, self.images)
        with self.assertRaisesRegex(ValueError, "Wrong area"):
            validate(self.folder, {"area030": 6280}, self.images)
        with self.assertRaisesRegex(ValueError, "replacement state"):
            validate(self.folder, areas)
        Image.new("RGB", (1280, 960), "black").save(path)
        with self.assertRaisesRegex(ValueError, "Invalid frame"):
            validate(self.folder, areas, self.images)
        hero_only = Image.new("RGB", (1280, 960), "black")
        hero_only.paste("blue", (600, 360, 680, 480))
        hero_only.save(path)
        with self.assertRaisesRegex(ValueError, "Missing field scenery"):
            validate(self.folder, areas, self.images)

    def test_gallery_keeps_one_control_per_area(self):
        shots = {mode: f"{mode}.png" for mode in ("plain", *BASE)}
        for mode, path in shots.items():
            color = "red" if mode == "plain" else "blue"
            Image.new("RGB", (8, 8), color).save(self.folder / path)
        row = {
            "area": "area129",
            "tick": 6280,
            "asset": self.images[0]["image"],
            "shots": shots,
        }
        (self.folder / "index.json").write_text(json.dumps([row]))
        rows = list(field_rows(self.root, self.root))
        self.assertEqual([r[0] for r in rows], [f"field4x-{e}" for e in BASE])
        self.assertEqual({r[7] for r in rows}, {"scenes/field4x/area129/plain.png"})
        for record in rows:
            self.assertEqual(
                record[1:7], ["area129", 6280, row["asset"], 100, 255, False]
            )
            self.assertTrue((self.root / record[8]).is_file())

    def test_native_field_is_nearest_enlarged_only_in_gallery(self):
        matrix = self.root / MATRIX
        matrix.mkdir()
        report = {
            "images": self.images,
            "reason": "frames reached",
            "artifacts": {"shots": [{"vblank": 6280}]},
        }
        (matrix / "report.json").write_text(json.dumps(report))
        (matrix / "log.txt").write_text("")
        path = matrix / "shot-6280.png"
        source = Image.new("RGB", (320, 240), "blue")
        source.putpixel((0, 0), (255, 0, 0))
        source.save(path)
        validate(matrix, {"area129": 6280}, self.images, "original")
        with self.assertRaisesRegex(ValueError, "Invalid frame"):
            validate(matrix, {"area129": 6280}, self.images, "enhanced")
        Image.new("RGB", (1280, 960), "blue").save(matrix / "control.png")
        row = {
            "area": "area129",
            "tick": 6280,
            "asset": self.images[0]["image"],
            "shots": {"plain": "control.png", "original": path.name},
        }
        (matrix / "index.json").write_text(json.dumps([row]))
        record, plain = field_rows(self.root, self.root)
        self.assertEqual(record[0], "field4x-original")
        self.assertEqual(record[4:7], [0.0, 0, False])
        self.assertEqual(record[7], record[8])
        self.assertEqual(record[7], "scenes/field4x/area129/original.png")
        self.assertEqual(plain[0], "field4x-plain")
        self.assertEqual(plain[4:7], [0.0013, 255, False])
        self.assertEqual(plain[7], record[7])
        self.assertEqual(plain[8], "scenes/field4x/area129/plain.png")
        with Image.open(self.root / record[-1]) as image:
            self.assertEqual(image.getpixel((3, 3)), (255, 0, 0))
            self.assertEqual(image.getpixel((4, 3)), (0, 0, 255))
        with Image.open(path) as original:
            self.assertEqual(original.size, (320, 240))

    def test_partial_gallery_rejects_mixed_camera_positions(self):
        matrix = self.root / MATRIX
        route = matrix / "test"
        areas = {"area129": 6280}
        steps = [[129, 1, 1]]
        modes = ["plain", "original", "enhanced"]
        for mode in modes:
            folder = route / mode
            folder.mkdir(parents=True)
            (folder / "report.json").write_text(json.dumps({"images": self.images}))
            (folder / "log.txt").write_text("")
            if mode == "plain":
                (folder / "keys.json").write_text('["draw"]')
            size = (320, 240) if mode == "original" else (1280, 960)
            Image.new("RGB", size, "red" if mode == "plain" else "blue").save(
                folder / "shot-6280.png"
            )
            proof = {
                "inputs": {
                    "areas": areas,
                    "steps": steps,
                    "settings": settings(mode),
                    "textures": "",
                },
                "outputs": artifacts(folder, areas, mode),
            }
            (folder / "proof.json").write_text(json.dumps(proof))
        (matrix / "plan.json").write_text(json.dumps({"test": areas}))
        rows = records(matrix, [("test", steps, areas)], modes)
        (matrix / "selection.json").write_text(json.dumps(rows))
        entries = list(field_rows(self.root, self.root, selection=True))
        self.assertEqual([r[4] for r in entries], [0.0, 100.0, 0.0])
        self.assertEqual(
            {r[7] for r in entries}, {"scenes/field4x/area129/original.png"}
        )
        path = route / "enhanced/proof.json"
        modified = json.loads(path.read_text())
        modified["inputs"]["steps"][0][1] = 2
        path.write_text(json.dumps(modified))
        with self.assertRaisesRegex(ValueError, "Stale field selection"):
            list(field_rows(self.root, self.root, selection=True))
        (matrix / "index.json").write_text(json.dumps(rows))
        with self.assertRaisesRegex(ValueError, "Stale field selection"):
            list(field_rows(self.root, self.root))

    def test_all_displayed_modes_keep_1x_native(self):
        self.assertEqual(
            settings("original"),
            ["--set", "video.look_preset=vanilla", "--internal-res", "1"],
        )
        self.assertIn("video.texture_scale=4x", settings("plain"))
        self.assertIn("video.texture_policy=all", settings("plain"))
        for mode in MODES:
            flags = settings(mode)
            self.assertEqual("--shot-present" in flags, mode != "original")
            if mode != "original":
                self.assertIn("video.aspect=display", flags)
                self.assertGreater(flags.index("video.aspect=display"), 1)
                self.assertEqual(flags[flags.index("--shot-present") + 1], "1280x960")

    def test_archive_regroup_preserves_only_unchanged_draws(self):
        packs = self.root / "editions/faithful/packs"
        packs.mkdir(parents=True)
        write_pack(packs / "faithful-4x.pk4", {"mod.toml": b"test"})
        key = "8x8-1234567890abcdef"

        def snapshot(keys):
            folder = Path(tempfile.mkdtemp(dir=self.root))
            return index_packs(self.root, "faithful", keys, folder)

        def build(name, **masks):
            path = packs / name
            files = {f"media/render/{key}.png": b"rgb"}
            files.update(
                {
                    f"media/{kind}/{key}.png": contents
                    for kind, contents in masks.items()
                }
            )
            path.unlink(missing_ok=True)
            write_pack(path, files)
            catalog(packs)
            return snapshot({key})[key]

        first, signature = build("faithful-menus-01.pk4")
        (packs / first.name).unlink()
        self.assertTrue(first.is_file())
        moved, same = build("faithful-icons-01.pk4")
        self.assertEqual(signature, same)
        self.assertNotEqual(first, moved)
        self.assertNotEqual(signature, build(moved.name, coverage=b"mask")[1])
        self.assertNotEqual(signature, build(moved.name, brightmaps=b"light")[1])
        with self.assertRaisesRegex(ValueError, "unmapped"):
            snapshot({key, "unknown"})

    def test_resume_rechecks_binary_disc_scripts_settings_and_captures(self):
        for name in ("app", "game.so", "input", "card1.mcr", "track.bin"):
            (self.root / name).write_bytes(b"first")
        disc = self.root / "disc.cue"
        disc.write_text('FILE "track.bin" BINARY')
        args = SimpleNamespace(
            binary=self.root / "app",
            disc=disc,
            input=self.root / "input",
            seed=self.root,
            validation=self.root,
        )
        matrix = self.root / MATRIX
        matrix.mkdir()
        spec = ("route", [[129, 1, 1]], {"area129": 6280})

        def fake(binary, disc, script, seed, folder, steps, ticks, packs, mode):
            folder.mkdir()
            (folder / "log.txt").write_text("mods   fieldscan enabled")
            (folder / "keys.json").write_text('["draw"]')
            (folder / "report.json").write_text(
                json.dumps(
                    {
                        "images": self.images,
                        "reason": "frames reached",
                        "artifacts": {"shots": [{"vblank": 6280}]},
                    }
                )
            )
            Image.new("RGB", (1280, 960), "red").save(folder / "shot-6280.png")

        with patch("studio.rendering.fields.capture", side_effect=fake):

            def run():
                return replay(args, inputs(args), "plain", {}, spec)

            self.assertTrue(run())
            complete = matrix / "index.json"
            complete.write_text("[]")
            self.assertFalse(run())
            self.assertTrue(complete.is_file())
            folder = matrix / "route/plain"
            (folder / "log.txt").write_text(
                "mods   fieldscan enabled\nERROR input route failed at line 8"
            )
            proof = json.loads((folder / "proof.json").read_text())
            proof["outputs"] = artifacts(folder, spec[2], "plain")
            (folder / "proof.json").write_text(json.dumps(proof))
            self.assertTrue(run())
            self.assertFalse(run())
            self.assertFalse(complete.exists())
            complete.write_text("[]")
            (matrix / "route/plain/proof.json").write_text("null")
            self.assertTrue(run())
            self.assertFalse(complete.exists())
            for name in ("app", "game.so", "input", "card1.mcr", "track.bin"):
                (self.root / name).write_bytes(b"second")
                self.assertTrue(run(), name)
                self.assertFalse(run(), name)
            with patch("studio.rendering.fields.settings", return_value=["changed"]):
                self.assertTrue(run())
                self.assertFalse(run())
            self.assertTrue(run())
            (matrix / "route/plain/shot-6280.png").write_bytes(b"damaged")
            self.assertTrue(run())
            self.assertFalse(run())

    def test_sweep_refuses_to_publish_after_live_inputs_change(self):
        args = SimpleNamespace(root=self.root)
        with (
            patch(
                "studio.rendering.fields.inputs", side_effect=[{"app": 1}, {"app": 2}]
            ),
            self.assertRaisesRegex(ValueError, "Inputs changed"),
        ):
            sweep(args, self.root, [], ["plain"])

        packs = self.root / "editions/faithful/packs"
        packs.mkdir(parents=True)
        (packs / "catalog.json").write_text("new")

        def previous(root, edition, keys, snapshot):
            (snapshot / "catalog.json").write_text("previous")
            return {}

        with (
            patch("studio.rendering.fields.inputs", return_value={}),
            patch("studio.rendering.fields.index_packs", side_effect=previous),
            self.assertRaisesRegex(ValueError, "Inputs changed"),
        ):
            sweep(args, self.root, [], ["faithful"])
