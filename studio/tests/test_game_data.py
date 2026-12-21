"""Public record IDs, packed growth fields, area scoping and safe PK4 recipes."""

import json
import sys
import tempfile
import tomllib
import unittest
from io import BytesIO, StringIO
from pathlib import Path
from unittest.mock import patch
from zipfile import ZipFile

from ..project import game_data as game


def fixture(root):
    data = root / "work/t2-prepared/data"
    tables = data / "tables"
    tables.mkdir(parents=True)
    records = {
        "items": {"price": 5, "flags": 3},
        "weapons": {
            "price": 50,
            "power": 2,
            "weight": 5,
            "element": 32,
            "equipability": 17,
        },
        "armor": {"price": 100, "power": 3, "weight": 6, "equipability": 2},
        "accessories": {"price": 1000, "weight": 1, "equipability": 3},
        "abilities": {
            "cost": 2,
            "power": 5,
            "element": 4,
            "flags": 106,
            "ability_flags": 8,
        },
        "shops": {"count": 1, "slots": [{"item_type": 1, "item_index": 23}] * 11},
        "level-growth": {
            "exp": 10,
            "hp": 2,
            "ap": 1,
            "power": 1,
            "defense": 2,
            "agility": 3,
            "intellect": 4,
            "ability": 70,
            "ability_candidate": 0,
        },
    }
    for key, row in records.items():
        name = {"abilities": "spells", "level-growth": "growth"}.get(key, key)
        rows = [{"name": f"Record {i}", **row} for i in range(game.COUNTS[name])]
        (tables / f"{key}.json").write_text(json.dumps(rows))
    enemy = {
        "name": "Moth",
        "enemy_id": 45,
        "level": 3,
        "hp": 12,
        "ap": 1,
        "power": 9,
        "defense": 2,
        "agility": 4,
        "intellect": 7,
        "zenny": 6,
        "exp": 10,
    }
    block = {
        "enemies": [{"name": ""}] * 7 + [enemy],
        "encounters": [{"enemies": [255] * 8, "appearance_rate": 0}] * 5
        + [{"enemies": [7] + [255] * 7, "appearance_rate": 2}] * 3,
    }
    (data / "encounters").mkdir()
    for area in (0, 24):
        (data / f"encounters/world00_area{area:03}.json").write_text(json.dumps(block))


def recipe(*changes):
    return {
        "version": 1,
        "id": "my-mod",
        "name": 'My "mod" · β',
        "changes": list(changes),
    }


def herb(price=50):
    return {"table": "items", "id": 3, "fields": {"price": price}}


class GameData(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        fixture(self.root)

    def test_index(self):
        output = self.root / "editor"
        game.index(self.root, output)
        data = json.loads((output / "index.json").read_bytes())
        from ..project.indexes import published

        self.assertEqual(json.loads(published(output)), data)
        self.assertFalse((output / "index.js").exists())
        tables = {t["id"]: t["rows"] for t in data["tables"]}
        self.assertEqual(tables["spells"][1]["values"]["targeting"], 106)
        self.assertEqual(tables["spells"][1]["values"]["flags"], 8)
        self.assertEqual(tables["growth"][99]["name"], "Nina · Level 1")
        self.assertEqual(tables["growth"][692]["name"], "Peco · Level 99")
        self.assertEqual(tables["shops"][0]["values"]["category11"], 1)
        self.assertEqual(tables["enemies"][0]["values"]["intelligence"], 7)
        self.assertEqual(
            [(r["area"], r["id"]) for r in tables["enemies"]], [(0, 7), (24, 7)]
        )
        self.assertEqual([r["id"] for r in tables["formations"]], [5, 6, 7] * 2)

    def test_reproducible_archive(self):
        growth = {
            "table": "growth",
            "id": 99,
            "fields": {"power": 10, "defense": 11, "intelligence": 6},
        }
        payload = game.cook(self.root, recipe(growth, herb()))
        self.assertEqual(payload, game.cook(self.root, recipe(herb(), growth)))
        with ZipFile(BytesIO(payload)) as archive:
            self.assertEqual(archive.namelist(), ["mod.toml", "scripts/data.luau"])
            manifest = tomllib.loads(archive.read("mod.toml").decode())
            self.assertNotIn("capabilities", manifest)
            self.assertEqual(manifest["name"], recipe()["name"])
            script = archive.read("scripts/data.luau").decode()
            self.assertIn('data.patch("items",3,{price=50})', script)
            self.assertIn("power_defense=171", script)
            self.assertIn("math.floor(row.agility_intelligence/16)*16+6", script)

    def test_scoped_patches(self):
        rows = [
            {"table": "enemies", "area": i, "id": 7, "fields": {"hp": 30 + i}}
            for i in (0, 24)
        ]
        formation = {
            "table": "formations",
            "area": 24,
            "id": 5,
            "fields": {"weight": 3},
        }
        with ZipFile(
            BytesIO(game.cook(self.root, recipe(*rows, formation)))
        ) as archive:
            self.assertNotIn("scripts/data.luau", archive.namelist())
            self.assertIn(b'"data.write"', archive.read("mod.toml"))
            script = archive.read("scripts/control.luau").decode()
            self.assertIn('mod.on("area.enter"', script)
            self.assertIn('if area==0 then\ndata.patch("enemies",7,{hp=30})', script)
            self.assertIn('if area==24 then\ndata.patch("enemies",7,{hp=54})', script)
            self.assertIn('data.patch("formations",5,{weight=3})', script)

    def test_active_stock_pair(self):
        row = {"table": "shops", "id": 0, "fields": {"category1": 4}}
        with self.assertRaisesRegex(ValueError, "vital_items"):
            game.cook(self.root, recipe(row))
        row["fields"]["item1"] = 15
        game.cook(self.root, recipe(row))
        row["fields"]["count"] = 12
        with self.assertRaisesRegex(ValueError, "count"):
            game.cook(self.root, recipe(row))

    def test_reject_unsafe_edits(self):
        bad = [{}, recipe(), recipe(herb(), herb(70))]
        for key, value in (
            ("id", "bad--id"),
            ("name", "bad\nname"),
            ("name", "β" * 65),
            ("version", True),
            ("script", "fake"),
        ):
            bad.append(recipe(herb()) | {key: value})
        for row in [
            {"id": -1},
            {"area": 0},
            {"id": False},
            {"id": 92},
            {"table": "actors"},
            {"table": "enemies", "id": 7},
            {"table": "enemies", "area": 1, "id": 7},
            {"table": "enemies", "area": 24, "id": 0},
            {"fields": {"description": 4}},
            {"fields": {}},
            {"fields": {"price=2} )": 2}},
            {"table": "growth", "fields": {"ability": 228}},
            {"table": "growth", "fields": {"power": 16}},
        ]:
            bad.append(recipe(herb() | row))
        bad.extend(recipe(herb(v)) for v in (False, 3.5, "2", -1, 65536, 5))
        for doc in bad:
            with self.subTest(doc=doc), self.assertRaises(ValueError):
                game.cook(self.root, doc)

    def test_write_budget(self):
        rows = [
            {"table": "growth", "id": i, "fields": {"hp": 3, "ap": 8}}
            for i in range(513)
        ]
        game.cook(self.root, recipe(*rows[:-1]))
        with self.assertRaisesRegex(ValueError, "1024"):
            game.cook(self.root, recipe(*rows))

    def test_cli_no_overwrite(self):
        source = self.root / "edits.json"
        source.write_text(json.dumps(recipe(herb())))
        output = self.root / "packs/test.pk4"
        with (
            patch.object(
                sys,
                "argv",
                ["game_data", "build", str(self.root), str(source), str(output)],
            ),
            patch.object(sys, "stderr", StringIO()),
        ):
            game.main()
            content = output.read_bytes()
            with self.assertRaises(SystemExit):
                game.main()
            self.assertEqual(output.read_bytes(), content)
        with self.assertRaisesRegex(ValueError, "Duplicate JSON"):
            json.loads('{"price":1,"price":2}', object_pairs_hook=game.unique)
