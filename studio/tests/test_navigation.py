"""Public search metadata, stable routes and deferred texture keys."""

import hashlib
import json
import tempfile
import unittest
from pathlib import Path

from ..project import indexes, navigation


class Navigation(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.gallery = {
            "sheets": [],
            "characters": {},
            "maps": [],
            "packs": [],
            "editions": [],
        }

    def index(self, folder, data):
        directory = self.root / folder
        indexes.publish_catalog(directory, data)

    def test_refresh_keeps_published_encounters_for_current_maps_only(self):
        for folder in ("maps", "disc"):
            (self.root / folder).mkdir()
        indexes.write(self.root / "disc/index.json", {})
        indexes.write(self.root / "maps/index.json", [{"area": "area024"}])
        indexes.write(
            self.root / "gallery-core.json",
            {
                "maps": [
                    {"area": "area032", "enemies": ["Removed"]},
                    {"area": "area024", "enemies": ["Goblin #7"]},
                ]
            },
        )
        data = navigation.inventory(self.root)
        results = list(navigation.rows(self.root, data))
        self.assertIn(
            ["Area 024", "field?area=024", "Field editor", "Goblin #7"], results
        )
        self.assertEqual(len(data["maps"]), 1)

    def test_area_links_require_a_matching_field_capture(self):
        (self.root / "scenes").mkdir()
        indexes.write(
            self.root / "scenes/index.json",
            [
                [mode, area, 2500, "", 0, 0, False, "a.png", "b.png"]
                for mode, area in (
                    ("field4x-revamp", "area024"),
                    ("field4x-hd", "area024"),
                    ("field", "area007"),
                    ("revamp", "area099"),
                )
            ],
        )
        self.gallery["maps"] = [{"area": f"area{area:03}"} for area in (7, 24, 99, 190)]
        rows = list(navigation.rows(self.root, self.gallery))
        self.assertEqual(
            [route for _, route, kind, _ in rows if kind == "Scene"],
            ["scenes?scene=area024"],
        )
        self.assertEqual(sum(r[2] == "3D maps" for r in rows), 4)

    def test_unpublished_local_records_stay_out_of_asset_search(self):
        directory = self.root / "data"
        directory.mkdir()
        data = {
            "tables": [
                {
                    "id": "items",
                    "label": "Items",
                    "rows": [{"name": "Private", "id": 0}],
                }
            ]
        }
        (directory / "index.json").write_text(json.dumps(data))
        self.assertEqual(list(navigation.rows(self.root, self.gallery)), [])
        indexes.publish_catalog(directory, data)
        self.assertEqual(len(list(navigation.rows(self.root, self.gallery))), 1)
        (directory / "index.json").write_text(json.dumps(data | {"draft": True}))
        self.assertEqual(list(navigation.rows(self.root, self.gallery)), [])

    def test_palette_search_uses_public_metadata_and_current_compact_index(self):
        folder = self.root / "palettes"
        folder.mkdir()
        record = {
            "id": "p_ryu",
            "source": "BIN/PL/PL001.EMI",
            "slot": 0,
            "character": "Ryu",
        }
        records = [
            record | {"words": [1234]},
            record | {"source": "/private/file"},
            record | {"id": "../secret"},
            record | {"slot": False},
            record | {"source": "BIN/../../private.EMI"},
        ]
        index = folder / "index.json"
        indexes.write(index, {"records": records})
        expected = ["Ryu · PL001 · Slot 0", "palettes?id=p_ryu", "Palette", "p_ryu"]
        self.assertEqual(list(navigation.rows(self.root, self.gallery)), [expected])
        compact = folder / "swatches.json"
        indexes.write(
            compact,
            {
                "records": [record],
                "sourceSha256": hashlib.sha256(index.read_bytes()).hexdigest(),
            },
        )
        self.assertEqual(list(navigation.rows(self.root, self.gallery)), [expected])
        indexes.write(index, {"records": []})
        self.assertEqual(list(navigation.rows(self.root, self.gallery)), [])
        index.unlink()
        self.assertEqual(list(navigation.rows(self.root, self.gallery)), [])

    def test_linked_palette_folder_is_ignored(self):
        other = self.root / "other"
        other.mkdir()
        indexes.write(
            other / "index.json",
            {"records": [{"id": "ok", "slot": 2, "source": "BIN/PRIVATE.EMI"}]},
        )
        (self.root / "palettes").symlink_to(other, target_is_directory=True)
        self.assertEqual(list(navigation.rows(self.root, self.gallery)), [])

    def test_texture_keys_are_separate_and_replaced_on_republish(self):
        key = "16x16-0000000000000001"
        self.gallery["packs"] = [{"file": "faithful-ui.pk4", "textures": [key]}]
        navigation.publish(self.root, self.gallery)
        names = (self.root / "studio-index.json").read_text()
        self.assertIn("textures?pack=ui", names)
        self.assertNotIn(key, names)
        self.assertNotIn("studioKeys", names)
        lookup = self.root / "studio-keys.json"
        self.assertEqual(lookup.read_text(), f'["{key}"]\n')
        self.gallery["packs"] = []
        navigation.publish(self.root, self.gallery)
        self.assertEqual(lookup.read_text(), "[]\n")

    def test_search_links_preserve_zero_ids_and_area_scope(self):
        self.index(
            "data",
            {
                "tables": [
                    {
                        "id": "spells",
                        "label": "Spells",
                        "rows": [{"name": "Inferno", "id": 93}],
                    },
                    {
                        "id": "enemies",
                        "label": "Enemy templates",
                        "rows": [
                            {"name": "Worker", "area": 0, "id": 0},
                            {"name": "Worker", "area": 2, "id": 0},
                        ],
                    },
                ]
            },
        )
        self.assertEqual(
            list(navigation.rows(self.root, self.gallery)),
            [
                [
                    "Inferno",
                    "data?table=spells&id=93",
                    "Game data",
                    "Spells · #93",
                ],
                *[
                    [
                        "Worker",
                        f"data?table=enemies&area={i}&id=0",
                        "Game data",
                        f"Enemy templates · Area {i:03d} · #0",
                    ]
                    for i in (0, 2)
                ],
            ],
        )

    def test_dialogue_indexes_only_area_summaries(self):
        self.index(
            "dialogue",
            {
                "banks": [
                    {
                        "area": 24,
                        "messages": [{"text": "Private text", "editable": False}],
                    },
                    {"area": 83, "messages": []},
                ]
            },
        )
        self.assertEqual(
            list(navigation.rows(self.root, self.gallery)),
            [
                [
                    "Area 024",
                    "dialogue?area=24",
                    "Dialogue",
                    "1 message · Read only",
                ],
                [
                    "Area 083",
                    "dialogue?area=83",
                    "Dialogue",
                    "No prepared dialogue",
                ],
            ],
        )
