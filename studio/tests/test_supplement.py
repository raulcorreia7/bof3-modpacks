"""Reproduce the supplemental capture plan with isolated synthetic replays."""

import hashlib
import json
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch
from zipfile import ZipFile

import numpy as np

from faithful import capture_info, catalog

from .. import extend, sources, textures, verify
from ..project import regroup, supplement
from .test_extend import capture


class Supplement(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.output = self.root / "output"
        originals = self.root / "originals"
        originals.mkdir()
        self.old = capture(originals, 1)
        (originals / "textures.json").write_text(json.dumps([{"id": self.old.stem}]))

    def run_plan(self, camp=None, extra=None):
        return supplement.supplement(
            self.root,
            self.output,
            self.root / "game",
            self.root / "disc",
            camp,
            extra_directory=extra,
        )

    def replay(self, binary, disc, work, script, frames, flags, **options):
        dumps = work / "dump"
        dumps.mkdir()
        capture(dumps, 1)
        if frames == 93000:
            (work / "saves").mkdir()
            (work / "saves/card1.mcr").write_bytes(b"camp")
        elif frames == 62500:
            self.assertIn("video.widescreen=21_9", options["settings"])
            self.assertNotIn("press cross every", script)
            with ZipFile(options["mods"][0]) as mod:
                self.assertIn(b"inventory.write", mod.read("mod.toml"))
            capture(dumps, 2)
            capture(dumps, 3)
            glyph = capture(dumps, 4)
            meta = dict(capture_info(glyph), page_x=960, bpp=0)
            glyph.with_suffix(".json").write_text(json.dumps(meta))
        else:
            self.assertEqual((options["camp"] / "card1.mcr").read_bytes(), b"camp")
            self.assertEqual(script, "wait vblanks 90\n")
            ((area, x, _),) = options["field"]["steps"]
            capture(dumps, area)
            if area == 75 and x == 12:
                capture(dumps, 76)
        return dumps

    def test_isolated_routes_and_group_ownership(self):
        def icons(root, folder, dumps):
            candidates = folder / "captures"
            candidates.mkdir(parents=True)
            path = capture(candidates, 3)
            self.assertTrue((dumps[0] / path.name).is_file())
            (folder / "index.json").write_text("[]")

        def portraits(root, folder, shop):
            candidates = folder / "candidates"
            candidates.mkdir(parents=True)
            capture(candidates, 6 if shop else 5)

        def landmarks(binary, disc, camp, folder, existing, *, extra_directory):
            self.assertEqual(len(existing), 11)
            folder.mkdir()
            capture(folder, 8)
            if extra_directory is not None:
                extra_directory.mkdir()
                capture(extra_directory, 9)
            return folder

        route = SimpleNamespace(
            flat="wait vblanks 90\nhold down left for 12\npress cross every 15 for 3500\n",
            requires=["fast-cd-load"],
        )
        groups = {
            "wide": [2],
            "commands": [3],
            "quantity": [4],
            "portraits": [5],
            "shopfaces": [6],
            "steelshore": [75],
            "steelpier": [76],
            "fieldviews": [7, 80, 120],
            "landmarks": [8],
        }
        counts = {name: len(colors) for name, colors in groups.items()}
        grouped = sorted(
            f"{name}/{capture(self.old.parent, color).stem}"
            for name, colors in groups.items()
            if name != "landmarks"
            for color in colors
        )
        digest = hashlib.sha256("\n".join(grouped).encode()).hexdigest()
        extra = self.root / "neighbors"
        with (
            patch.object(supplement, "COUNTS", counts),
            patch.object(supplement, "GROUP_DIGEST", digest),
            patch.object(supplement, "route", return_value=route),
            patch.object(supplement.base, "replay", side_effect=self.replay),
            patch.object(supplement.icons, "export", side_effect=icons),
            patch.object(supplement.portraits, "export", side_effect=portraits),
            patch.object(supplement.landmarks, "capture", side_effect=landmarks),
        ):
            self.assertEqual(self.run_plan(), counts)
            default = self.output
            self.output = self.root / "extended"
            self.assertEqual(self.run_plan(extra=extra), counts)
        self.assertEqual(
            set(self.root.iterdir()), {default, self.output, self.old.parent, extra}
        )
        self.assertEqual(next(extra.glob("*.bin")).read_bytes()[0], 9)
        self.assertEqual({p.name for p in self.output.iterdir()}, set(counts))
        for folder in self.output.iterdir():
            self.assertEqual(len(list(folder.iterdir())), 2 * counts[folder.name])
            for path in folder.glob("*.bin"):
                self.assertNotEqual(path.stem, self.old.stem)
                self.assertEqual(capture_info(path)["id"], path.stem)
                self.assertEqual(
                    (default / folder.name / path.name).read_bytes(), path.read_bytes()
                )
        self.assertEqual(
            next((self.output / "quantity").glob("*.bin")).read_bytes()[0], 4
        )

    def test_rejects_reuse_and_missing_card_before_replay(self):
        with self.assertRaisesRegex(ValueError, "card1.mcr"):
            self.run_plan(self.root)
        with self.assertRaisesRegex(ValueError, "separate directories"):
            self.run_plan(extra=self.output / "extra")
        with self.assertRaises(FileExistsError):
            self.run_plan(extra=self.old.parent)
        self.output.mkdir()
        with self.assertRaises(FileExistsError):
            self.run_plan()

    def test_no_partial_output_after_failed_capture(self):
        (self.root / "card1.mcr").write_bytes(b"camp")

        def landmarks(binary, disc, camp, folder, existing, *, extra_directory):
            self.assertEqual(list(camp.iterdir()), [camp / "card1.mcr"])
            (camp / "card1.mcr").write_bytes(b"modified")
            folder.mkdir()
            capture(folder, 8)
            extra_directory.mkdir()
            capture(extra_directory, 9)
            return folder

        extra = self.root / "neighbors"
        with (
            patch.object(supplement, "journey"),
            patch.object(supplement, "rooms"),
            patch.object(supplement, "COUNTS", {"landmarks": 1}),
            patch.object(supplement.landmarks, "capture", side_effect=landmarks),
            self.assertRaisesRegex(ValueError, "Supplemental render keys differ"),
        ):
            self.run_plan(self.root, extra)
        self.assertFalse(self.output.exists())
        self.assertFalse(extra.exists())
        self.assertEqual((self.root / "card1.mcr").read_bytes(), b"camp")

    def test_route_drift(self):
        with self.assertRaisesRegex(ValueError, "battle route"):
            supplement.inventory_route("wait vblanks 100")

    def test_lettering_batches_and_landmark_split(self):
        groups = {f"glyph{i:04}": "lettering" for i in range(1168)}
        groups.update({f"landmark{i:04}": "landmarks" for i in range(966)})
        labels = supplement.pack_owners(groups)
        glyphs = [labels[f"glyph{i:04}"] for i in range(1168)]
        counts = [glyphs.count(f"faithful-lettering-{i:02}") for i in range(1, 5)]
        self.assertEqual(counts, [479, 146, 143, 400])
        self.assertEqual(labels["landmark0752"], "faithful-landmarks-01")
        self.assertEqual(labels["landmark0753"], "faithful-landmarks-02")

    def test_rolls_back_neighbors_if_destination_becomes_occupied(self):
        (self.root / "card1.mcr").write_bytes(b"camp")
        extra = self.root / "neighbors"

        def landmarks(binary, disc, camp, folder, existing, *, extra_directory):
            folder.mkdir()
            capture(folder, 8)
            extra_directory.mkdir()
            capture(extra_directory, 9)
            self.output.mkdir()
            (self.output / "existing").write_bytes(b"preserve")
            return folder

        with (
            patch.object(supplement, "journey"),
            patch.object(supplement, "rooms"),
            patch.object(supplement, "finish", return_value={"landmarks": 1}),
            patch.object(supplement.landmarks, "capture", side_effect=landmarks),
            self.assertRaises(OSError),
        ):
            self.run_plan(self.root, extra)
        self.assertFalse(extra.exists())
        self.assertEqual((self.output / "existing").read_bytes(), b"preserve")


class Apply(unittest.TestCase):
    def setUp(self):
        work = Path(self.enterContext(tempfile.TemporaryDirectory()))
        root = self.root = work / "studio"
        root.mkdir()
        captures = work / "initial"
        captures.mkdir()
        old = {p.stem: p for p in (capture(captures, i) for i in range(6))}
        extend.prepare_captures(root, old, "camp")
        catalog(root / "editions/faithful/packs")
        sources.consolidate(root, old)
        first, second, icon, face, light, last = sorted(old)
        regroup.regroup(root, "camp", {last}, part=2)
        (root / "maps").mkdir()
        (root / "maps/index.json").write_text("[]")

        self.output = work / "output"
        new = {}
        for i, group in enumerate(("commands", "quantity", "shopfaces", "landmarks")):
            dest = self.output / group
            dest.mkdir(parents=True)
            new[group] = capture(dest, 50 + i).stem
        self.expected = {
            first: "faithful-camp-01",
            second: "faithful-camp-02",
            last: "faithful-camp-02",
            icon: "faithful-icons-01",
            face: "faithful-portraits-01",
            light: "faithful-lighting-01",
            new["commands"]: "faithful-icons-01",
            new["quantity"]: "faithful-lettering-05",
            new["shopfaces"]: "faithful-portraits-01",
            new["landmarks"]: "faithful-landmarks-01",
        }
        grouped = sorted(f"{g}/{key}" for g, key in new.items() if g != "landmarks")
        digest = hashlib.sha256("\n".join(grouped).encode()).hexdigest()

        def commands(root, dest):
            dest.mkdir()
            (dest / "index.json").write_text(json.dumps([{"key": icon}]))
            (dest / "extras.json").write_text(json.dumps([{"key": new["commands"]}]))

        self.enterContext(
            patch.multiple(
                supplement,
                PART_STARTS={"camp": (1,)},
                GROUP_DIGEST=digest,
                COUNTS=dict.fromkeys(new, 1),
                OWNER_DIGEST=supplement.owner_digest(self.expected),
            )
        )
        self.enterContext(
            patch.multiple(supplement.lamps, LANTERNS=(light,), CANDLES=(), SPARKS=())
        )
        self.enterContext(patch.object(supplement.icons, "export", commands))
        self.enterContext(
            patch.object(supplement.portraits, "export", return_value=[{"key": face}])
        )
        self.enterContext(patch.object(supplement.base, "map_uploads", return_value={}))

    def snapshot(self):
        return {
            p.relative_to(self.root): p.read_bytes() if p.is_file() else None
            for p in self.root.rglob("*")
        }

    def test_apply_cached_cli_reuses_art_and_keeps_stable_owners(self):
        packs = self.root / "editions/faithful/packs"
        old = {}
        for key, path in textures.index_packs(packs).items():
            with ZipFile(path) as archive:
                old[key] = archive.read(f"media/render/{key}.png")
        with (
            patch(
                "sys.argv", ["supplement", str(self.root), str(self.output), "--apply"]
            ),
            patch.object(supplement.paths, "require_disc", side_effect=AssertionError),
        ):
            supplement.main()
        index = textures.index_packs(packs)
        self.assertEqual({key: path.stem for key, path in index.items()}, self.expected)
        for key, data in old.items():
            with ZipFile(index[key]) as archive:
                self.assertEqual(archive.read(f"media/render/{key}.png"), data)
        verify.verify_textures(self.root, "faithful", pixels=True)
        manifest = sources.load_sources(self.root / "sources.json")
        self.assertEqual(manifest.keys(), self.expected.keys())
        self.assertTrue(
            all(path.is_relative_to(self.root) for path in manifest.values())
        )
        before = self.snapshot()
        self.assertEqual(supplement.apply(self.root, self.output), len(self.expected))
        self.assertEqual(self.snapshot(), before)

    def test_ownership_drift_fails_before_publication(self):
        before = self.snapshot()
        with (
            patch.object(supplement, "PART_STARTS", {}),
            self.assertRaisesRegex(ValueError, "pack ownership"),
        ):
            supplement.apply(self.root, self.output)
        self.assertEqual(self.snapshot(), before)

    def test_corrupt_cached_capture_cannot_be_applied(self):
        before = self.snapshot()
        next((self.output / "commands").glob("*.bin")).write_bytes(b"corrupt")
        with self.assertRaisesRegex(ValueError, "Capture mismatch"):
            supplement.apply(self.root, self.output)
        self.assertEqual(self.snapshot(), before)

    def test_rollback_restores_existing_destinations_and_raw_sources(self):
        before = self.snapshot()
        rename = Path.rename

        def fail(path, dest):
            if path.name == "sources.json" and dest == self.root / "sources.json":
                raise OSError("interrupted publication")
            return rename(path, dest)

        with (
            patch.object(Path, "rename", fail),
            self.assertRaisesRegex(OSError, "interrupted publication"),
        ):
            supplement.apply(self.root, self.output)
        self.assertEqual(self.snapshot(), before)

    def test_maps_include_blank_cells_and_keep_geometry_metadata(self):
        stage = self.root / "stage"
        stage.mkdir()
        index = self.root / "maps/index.json"
        row = {"area": "area003", "quads": 12, "layers": 2, "packs": ["old.pk4"]}
        index.write_text(json.dumps([row]))
        digest = hashlib.sha256(bytes(16 * 16 * 4)).hexdigest()
        records = [{"width": 16, "height": 16, "source_sha256": digest, "id": "blank"}]
        entries = {"world_area003": {}}
        colors = np.zeros((1, 256), dtype="<u2")
        tiles = [(0, np.zeros(shape, np.uint8), "") for shape in [(2, 2), (16, 16)]]
        with (
            patch.object(supplement.base, "map_uploads", return_value=entries),
            patch.object(supplement.base, "map_data", return_value=(None, colors)),
            patch.object(supplement.map_bindings, "_tiles", return_value=tiles),
        ):
            supplement.map_index(self.root, stage, records, {"blank": "new"})
        self.assertEqual(json.loads(index.read_bytes()), [row])
        self.assertEqual(
            json.loads((stage / "maps/index.json").read_bytes()),
            [dict(row, packs=["new.pk4"])],
        )
