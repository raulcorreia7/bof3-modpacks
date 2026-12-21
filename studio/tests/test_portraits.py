"""Verify portrait ownership by pixel identity and preserve unobserved atlas cells."""

import json
import tempfile
import unittest
from pathlib import Path

from PIL import Image

from faithful import collect

from ..artwork.portraits import export, read_portrait
from ..project.regroup import selection


class Portraits(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.catalog = self.root / "work/t1-extracted/catalog"
        directory = self.catalog / "texture/BIN/ETC/SHOP"
        directory.mkdir(parents=True)
        (directory / "1.img").write_bytes(bytes([17]) * 32768)
        (directory / "1.clut-176-482.png").touch()
        palette = self.catalog / "palette/BIN/ETC/FIRST/10.clut"
        palette.parent.mkdir(parents=True)
        palette.write_bytes(bytes([31, 0]) * 256)
        prepared = self.root / "work/t2-prepared"
        prepared.mkdir()
        image = prepared / "source.png"
        Image.new("RGBA", (40, 48), "red").save(image)
        self.record = {
            "id": "portrait:etc_shop:00",
            "kind": "portrait",
            "record": 0,
            "source": "BIN/ETC/SHOP.EMI",
            "path": str(image),
            "rect": [120, 0, 40, 48],
            "clut": [176, 482],
            "clut_words": [31] * 16,
        }
        alias = dict(self.record, id="portrait:etc_shop:09", record=9)
        (prepared / "prepared.json").write_text(
            json.dumps({"textures": [self.record, alias]})
        )
        (self.root / "sources.json").write_text("{}")
        (self.root / "originals").mkdir()
        self.metadata = self.root / "originals/textures.json"
        self.metadata.write_text("[]")

    def test_derivation_is_distinct_from_capture(self):
        dest = self.root / "first"
        (row,) = export(self.root, dest)
        self.assertEqual(row["records"], [0, 9])
        self.assertFalse(row["observed"])
        self.assertEqual(json.loads((dest / "index.json").read_text()), [])
        captures = dest / "candidates"
        key = row["key"]
        self.assertEqual(selection([dest / "complete.json"]), {key})
        self.assertEqual(set(collect([("faces", captures)])), {key})
        pack = self.root / "originals/faithful-party-01"
        pack.mkdir()
        (pack / f"{key}.png").write_bytes(Path(self.record["path"]).read_bytes())
        self.metadata.write_text(json.dumps([{"id": key, "pack": pack.name}]))
        (self.root / "sources.json").write_text(
            json.dumps({key: str(captures / f"{key}.bin")})
        )
        installed = self.root / "second"
        (current,) = export(self.root, installed)
        self.assertFalse(current["observed"])
        self.assertEqual(selection([installed / "index.json"]), {key})
        self.assertFalse(list((installed / "candidates").iterdir()))

    def test_shop_uses_different_origin_and_dimensions(self):
        dest = self.root / "shop"
        (row,) = export(self.root, dest, shop=True)
        self.assertEqual(row["rect"], [123, 5, 36, 40])
        self.assertIn(row["key"], collect([("shopfaces", dest / "candidates")]))

    def test_edited_art_or_palette_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "Palette mismatch"):
            read_portrait(self.catalog, dict(self.record, clut_words=[0] * 16))
        Image.new("RGBA", (40, 48), "blue").save(self.record["path"])
        with self.assertRaisesRegex(ValueError, "Portrait mismatch"):
            read_portrait(self.catalog, self.record)
