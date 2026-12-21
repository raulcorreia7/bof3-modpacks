"""Public Rune metadata stays independent of source paths and project settings."""

import hashlib
import json
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

from ..app_catalog import publish

KEY = "16x8-0123456789abcdef"
PACK = "faithful-areas-000-01"
TEXTURE = {"id": KEY, "width": 16, "height": 8, "pack": PACK}
BANK = {
    "id": "sprite:enemy_012_00:s0",
    "folder": "enemy_012_00-s0",
    "count": 1,
    "unique": 1,
}
SHEET = f"frames/{BANK['folder']}/frames.json"
FRAME = {
    "file": "0000.png",
    "offset": [2, 4],
    "size": [32, 48],
    "duration": 33,
    "name": "Turn left",
}
TAG = {
    "name": "Upper / core · 00",
    "from": 0,
    "to": 0,
    "direction": "forward",
    "loopFrom": 0,
    "slots": [1],
    "scene": 781,
}


class PublicCatalog(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name) / "project"
        self.output = Path(folder.name) / "catalog"
        self.output.mkdir()

    def write(self, name, data=None):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(data))

    def read(self, name):
        return json.loads((self.output / name).read_bytes())

    def seed(self, frame=FRAME, tag=TAG):
        private = {"source": "/home/private/raw.iso", "local": {"path": "C:\\private"}}
        self.write("originals/textures.json", [{**TEXTURE, **private, "clut": 123}])
        self.write("frames/index.json", [{**BANK, **private}])
        self.write(
            SHEET,
            {
                "id": BANK["id"],
                "scale": 4,
                "frames": [{**frame, **private}],
                "tags": [{**tag, **private}],
                **private,
            },
        )

    def test_stale_swatches_do_not_override_the_editable_palette_library(self):
        self.write("palettes/index.json", {"records": [1]})
        digest = hashlib.sha256(
            (self.root / "palettes/index.json").read_bytes()
        ).hexdigest()
        self.write("palettes/swatches.json", {"sourceSha256": digest})
        publish(self.root, self.output)
        self.assertIn("palettes/swatches.json", self.read("files.json")["files"])
        self.write("palettes/index.json", {"records": [2]})
        publish(self.root, self.output)
        self.assertNotIn("palettes/swatches.json", self.read("files.json")["files"])
        self.assertIn("palettes/index.json", self.read("files.json")["files"])

    def test_only_public_shapes_and_sparse_installed_assets(self):
        self.seed()
        files = [
            f"editions/revamp/coverage/{KEY}.png",
            f"editions/remaster/brightmaps/{KEY}.png",
            f"brightmaps/{PACK}/{KEY}.png",
            "editions/revamp/packs/catalog.json",
            "addons/faithful-items.pk4",
            "addons/illustrated-items.pk4",
            "movies/anime.pk4",
            "audio/packs/banks/banks.pk4",
            "audio/packs/banks/by-bank/battle_1.pk4",
            "audio/packs/xa/xa-magic-01.pk4",
        ]
        for path in files + [
            f"editions/revamp/upscaled/{PACK}/{KEY}.png",
            "editions/revamp/coverage/16x8-ffffffffffffffff.png",
            f"editions/private/coverage/{KEY}.png",
            f"brightmaps/faithful-other/{KEY}.png",
            "audio/packs/xa/index.json",
            "addons/private.pk4",
            "movies/private.pk4",
            "frames/personal/frames.json",
            "sprite-editions/revamp/private/settings.json",
            f"sprite-editions/revamp/{BANK['folder']}/0000.png",
        ]:
            self.write(path)
        publish(self.root, self.output)
        self.assertEqual(self.read("originals/textures.json"), [TEXTURE])
        self.assertEqual(self.read("frames/index.json"), [BANK])
        self.assertEqual(
            self.read(SHEET),
            {"id": BANK["id"], "scale": 4, "frames": [FRAME], "tags": [TAG]},
        )
        self.assertEqual(
            self.read("files.json"),
            {
                "files": sorted(
                    [*files, "originals/textures.json", "frames/index.json"]
                ),
                "dirs": [
                    f"frames/{BANK['folder']}",
                    "sprite-editions/revamp",
                    f"sprite-editions/revamp/{BANK['folder']}",
                ],
            },
        )
        outputs = {
            p.relative_to(self.output).as_posix()
            for p in self.output.rglob("*")
            if p.is_file()
        }
        self.assertEqual(
            outputs,
            {"files.json", "originals/textures.json", "frames/index.json", SHEET},
        )

    def test_private_labels_are_replaced_without_losing_frame_timing(self):
        self.seed(
            {**FRAME, "name": "C:\\private\\actor"},
            {**TAG, "name": "/home/private", "direction": "../work"},
        )
        publish(self.root, self.output)
        sheet = self.read(SHEET)
        self.assertEqual(sheet["frames"], [{**FRAME, "name": "Frame 0"}])
        self.assertEqual(sheet["tags"][0]["name"], "Animation 0")
        self.assertNotIn("direction", sheet["tags"][0])

    def test_path_components_are_validated_before_use(self):
        for path, data in [
            ("originals/textures.json", [{**TEXTURE, "pack": "faithful-../private"}]),
            ("frames/index.json", [{**BANK, "folder": "../../private"}]),
            (SHEET, {"id": BANK["id"], "frames": [{**FRAME, "file": "../0000.png"}]}),
        ]:
            with self.subTest(path=path):
                self.seed()
                self.write(path, data)
                with self.assertRaises(ValueError):
                    publish(self.root, self.output)

    def test_symlinks_and_absent_indexes_do_not_publish_data(self):
        self.write("private/faithful.pk4")
        self.write("private/textures.json", [TEXTURE])
        (self.root / "movies").symlink_to(
            self.root / "private", target_is_directory=True
        )
        (self.root / "originals").symlink_to(
            self.root / "private", target_is_directory=True
        )
        publish(self.root, self.output)
        self.assertEqual(self.read("files.json"), {"files": [], "dirs": []})
        self.assertEqual(self.read("originals/textures.json"), [])
        self.assertEqual(self.read("frames/index.json"), [])

    def test_public_indexes_keep_exact_source_bytes_including_line_endings(self):
        indexes = {
            "data": ("gameData", b'{"value":42}'),
            "dialogue": ("dialogueData", b'{"text":"a"}\r\n'),
        }
        for folder, (variable, data) in indexes.items():
            path = self.root / folder
            path.mkdir(parents=True)
            (path / "index.json").write_bytes(data)
            (path / "index.js").write_bytes(
                b"window." + variable.encode() + b"=" + data.rstrip() + b";\n"
            )
        publish(self.root, self.output)
        self.assertEqual(
            self.read("files.json")["files"], ["data/index.json", "dialogue/index.json"]
        )
        for folder, (_, data) in indexes.items():
            self.assertEqual((self.output / folder / "index.json").read_bytes(), data)

    def test_unpublished_catalog_changes_and_linked_copies_are_private(self):
        self.write("data/index.json", {"private": True})
        (self.root / "data/index.js").write_bytes(b"window.gameData={};\n")
        self.write("private.json", {})
        self.write("dialogue/index.js")
        (self.root / "dialogue/index.js").write_bytes(b"window.dialogueData={};\n")
        (self.root / "dialogue/index.json").symlink_to(self.root / "private.json")
        publish(self.root, self.output)
        self.assertFalse((self.output / "dialogue/index.json").exists())
        self.assertFalse((self.output / "data/index.json").exists())
        self.assertEqual(self.read("files.json")["files"], [])

    def test_refuse_project_as_destination(self):
        self.seed()
        with self.assertRaises(ValueError):
            publish(self.root, self.root)
        self.assertIn("source", json.loads((self.root / SHEET).read_bytes()))
