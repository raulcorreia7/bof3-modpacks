"""One pose can have several dispatch addresses and different GPU draws."""

import json
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

import numpy as np
from PIL import Image

from ..actors import actor_bindings as bindings
from ..actors.character_packs import Cell, key_for


class ActorBindings(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        pixels = np.array([[[255, 0, 0, 255], [0, 255, 0, 255]]], np.uint8)
        battle = pixels.copy()
        battle[:, :, 3] = 128
        self.wide = key_for(2, 1, pixels.tobytes())[0]
        self.stp = key_for(2, 1, battle.tobytes())[0]
        self.split = {key_for(1, 1, p.tobytes())[0] for p in pixels[0]}
        self.keys = self.split | {self.wide, self.stp}
        for n in range(2):
            Image.fromarray(pixels).save(self.root / f"{n:04}.png")

        tag = {"name": "Idle · 00", "from": 0, "to": 0, "canonical": "hero-s0#0"}
        self.sheets = {
            "hero-s0": {
                "character": "Ryu (young)",
                "animations": [tag, tag | {"from": 1, "to": 1, "name": "Copy"}],
            },
            "field-s2": {"character": "Ryu (young)", "animations": [tag]},
            "other-s0": {"character": "Ryu (pajamas)", "animations": [tag]},
        }
        poses = {
            "hero-s0": [Cell(0, 0, False, pixels, battle=battle)],
            "field-s2": [Cell(x, 0, False, pixels[:, x : x + 1]) for x in range(2)],
            "other-s0": [Cell(0, 0, False, pixels)],
        }

        (self.root / "frames").mkdir()
        self.blank = set()

        def book(root, catalog, folder):
            def cells(index, step):
                return [] if (folder, index, step) in self.blank else poses[folder]

            return SimpleNamespace(cells=cells), None, root

        self.book = self.enterContext(patch.object(bindings, "book", side_effect=book))

    def select(self, keys):
        (self.root / "characters.json").write_text(json.dumps({"sheets": self.sheets}))
        order = [{"folder": name} for name in reversed(self.sheets)]
        (self.root / "frames/index.json").write_text(json.dumps(order))
        rows = list(bindings.selections(self.root, keys))
        by_id = {r["id"]: r for r in rows}
        self.assertEqual(len(by_id), len(rows))
        return by_id

    def test_actor_local_aliases_preserve_visible_cell_and_stp_variants(self):
        rows = self.select(self.keys)
        self.assertEqual(self.book.call_count, len(self.sheets))
        self.assertEqual(
            rows["motion:hero-s0#0"],
            {
                "id": "motion:hero-s0#0",
                "kind": "Animation",
                "name": "Ryu (young) · Idle · 00",
                "keys": sorted(self.keys),
                "sheet": "hero-s0",
                "clip": 0,
                "frame": 0,
            },
        )
        self.assertEqual(rows["actor:ryu-young"]["keys"], sorted(self.keys))
        self.assertEqual(rows["actor:ryu-pajamas"]["keys"], [self.wide])
        self.assertEqual(rows["motion:other-s0#0"]["keys"], [self.wide])
        self.assertEqual(len(rows), 4)

    def test_alias_only_install_keeps_first_id_and_drops_empty_sets(self):
        self.sheets["empty-s0"] = {"character": "Empty", "animations": []}
        self.sheets["field-s2"]["animations"] = [
            self.sheets["field-s2"]["animations"][0] | {"from": 1, "to": 1}
        ]
        installed = self.split.copy()
        rows = self.select(installed)
        self.assertEqual(set(rows), {"actor:ryu-young", "motion:hero-s0#0"})
        self.assertEqual(rows["motion:hero-s0#0"]["keys"], sorted(self.split))
        self.assertEqual(rows["actor:ryu-young"]["sheet"], "hero-s0")
        self.assertEqual(rows["actor:ryu-young"]["frame"], 0)
        self.assertEqual(installed, self.split)
        self.assertEqual(self.select(set()), {})

    def test_preview_uses_first_visible_step_and_prefers_idle_then_movement(self):
        tags = self.sheets["hero-s0"]["animations"]
        tags[0] = tags[0] | {"name": "Action"}
        tags[1] = {"name": "Walk", "from": 2, "to": 3, "canonical": "hero-s0#1"}
        self.blank.add(("hero-s0", 1, 0))
        Image.new("RGBA", (2, 1)).save(self.root / "0002.png")
        (self.root / "0003.png").write_bytes((self.root / "0001.png").read_bytes())
        rows = self.select(self.keys)
        for key in ("actor:ryu-young", "motion:hero-s0#1"):
            self.assertEqual(rows[key]["clip"], 1)
            self.assertEqual(rows[key]["frame"], 3)

        tags[0]["name"] = "Idle"
        self.assertEqual(self.select(self.keys)["actor:ryu-young"]["frame"], 0)
        self.sheets["field-s2"]["animations"] = [tags[0] | {"canonical": "field-s2#0"}]
        self.assertEqual(self.select(self.keys)["actor:ryu-young"]["sheet"], "field-s2")

    def test_colliding_actor_names_are_stable_across_pack_choices(self):
        for sheet in self.sheets.values():
            sheet["character"] = "Hero?" if "young" in sheet["character"] else "Hero!"
        full = self.select(self.keys)
        partial = self.select({self.stp})
        actors = {r["name"]: k for k, r in full.items() if r["kind"] == "Character"}
        self.assertNotEqual(actors["Hero?"], actors["Hero!"])
        self.assertIn(actors["Hero?"], partial)
        self.assertNotIn(actors["Hero!"], partial)
