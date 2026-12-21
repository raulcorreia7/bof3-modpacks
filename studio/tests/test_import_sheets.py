import json
import shutil
import tempfile
import unittest
from pathlib import Path

from PIL import Image

from studio.actors import characters, sprites
from studio.actors.import_sheets import INDEX, PREPARED, merge, read


def write(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, sort_keys=True))


def project(root, bank):
    folder = bank + "-s0"
    key = f"sprite:{bank}:s0"
    base = root / PREPARED / "sprites" / bank
    native = base / "s0_frames"
    native.mkdir(parents=True)
    one = Image.new("RGBA", (1, 1), "orange")
    one.save(native / "0000.png")
    one.save(base / "s0.png")
    write(base / "s0.json", {})
    row = {
        "id": key,
        "bank": bank,
        "section": 0,
        "path": str(base / "s0.png"),
        "json": str(base / "s0.json"),
        "frames_dir": str(native),
        "frame_count": 1,
    }
    write(root / PREPARED / "prepared.json", {"sprites": [row], "other": 12})
    write(root / INDEX, [{"folder": folder, "id": key, "count": 1, "unique": 1}])
    frame = {"file": "0000.png", "size": [4, 4], "offset": [0, 0], "duration": 100}
    doc = {
        "id": key,
        "scale": 4,
        "frames": [frame],
        "tags": [{"from": 0, "to": 0, "name": "Idle", "direction": "forward"}],
    }
    write(root / "frames" / folder / "frames.json", doc)
    one.resize((4, 4)).save(root / "frames" / folder / "0000.png")
    layer = root / "sprite-editions/faithful"
    crops = {key: list(map(str, c.paths)) for key, c in sprites.collect(root).items()}
    write(layer / "manifest.json", {"edition": "faithful", "crops": crops})
    shutil.copytree(root / "frames" / folder, layer / folder)


class ImportSheetsTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.target = Path(tmp.name) / "studio"
        self.source = Path(tmp.name) / "enemy"
        project(self.target, "plchar_pl012")
        project(self.source, "enemy_005_00")
        write(
            self.source / "enemies.json",
            {"enemy_005_00-s0": {"character": "Enemy", "group": "Enemies"}},
        )
        write(self.source / "enemy-sources.json", {"sheets": {"enemy_005_00": {}}})

    def test_only_the_managed_enemy_stage_may_be_inside_the_project(self):
        from studio.paths import build_root
        from studio.project import config

        config.save(self.target, config.initial("Test"))
        nested = build_root(self.target) / "validation/enemies"
        with self.assertRaisesRegex(ValueError, "Separate source"):
            merge(nested.parent, self.target)
        nested.parent.mkdir(parents=True)
        self.source.rename(nested)
        merge(nested, self.target, ["bicubic"])
        self.assertEqual(len(read(self.target / INDEX)), 2)

    def test_append_rerun_and_incremental_layer(self):
        merge(self.source, self.target, ["bicubic"])
        self.assertFalse(
            (self.target / "sprite-editions/faithful/enemy_005_00-s0").exists()
        )
        prepared = read(self.target / PREPARED / "prepared.json")
        self.assertEqual(prepared["other"], 12)
        for key in ("path", "json", "frames_dir"):
            path = Path(prepared["sprites"][-1][key])
            self.assertTrue(path.is_relative_to(self.target) and path.exists())
        for _ in range(2):
            merge(self.source, self.target)
            sprites.render(self.target, sprites.collect(self.target), "faithful")
            self.assertEqual(
                read(self.target / "characters.json"), characters.build(self.target)
            )
            self.assertEqual(len(read(self.target / INDEX)), 2)
        self.assertTrue((self.source / "frames/enemy_005_00-s0/0000.png").exists())

    def test_conflict_prevents_partial_import(self):
        conflict = self.target / "sprite-editions/faithful/enemy_005_00-s0/0000.png"
        conflict.parent.mkdir()
        conflict.write_bytes(b"edited")
        with self.assertRaisesRegex(ValueError, "Conflicting"):
            merge(self.source, self.target)
        self.assertEqual(conflict.read_bytes(), b"edited")
        self.assertEqual(len(read(self.target / INDEX)), 1)
        self.assertFalse((self.target / "frames/enemy_005_00-s0").exists())

    def test_rejects_mixed_sprite_recipes(self):
        write(
            self.source / "sprite-editions/faithful/render.json",
            {"pipeline": 1, "revision": 2},
        )
        with self.assertRaisesRegex(ValueError, "different sprite recipes"):
            merge(self.source, self.target)
        self.assertEqual(len(read(self.target / INDEX)), 1)

    def test_move_after_extraction(self):
        relocated = self.source.rename(self.source.with_name("relocated"))
        merge(relocated, self.target)
        sprites.render(self.target, sprites.collect(self.target), "faithful")

    def test_unfinished_layer_rejected(self):
        layer = self.source / "sprite-editions/faithful"
        layer.rename(layer.with_name(".faithful.partial"))
        with self.assertRaisesRegex(ValueError, "Unfinished editions"):
            merge(self.source, self.target, ["faithful"])
        self.assertEqual(len(read(self.target / INDEX)), 1)
