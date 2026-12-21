"""Small synthetic PS1 uploads exercise the icon key and capture contract."""

import json
import tempfile
import unittest
from collections import Counter
from pathlib import Path

import numpy as np
from PIL import Image

from faithful import collect

from ..artwork.icons import PAGES, decode, export, icons, measured, sheet


class Icons(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)

    def test_icon_ids_and_palette_columns(self):
        specs = list(icons())
        self.assertEqual(
            Counter(i.kind for i in specs),
            {"row": 23, "cell": 21, "stat": 8, "wheel": 7, "bar": 6, "expanded": 5},
        )
        self.assertEqual(len({(i.kind, i.icon) for i in specs}), len(specs))
        self.assertEqual(
            [i.icon for i in specs if i.kind == "row" and i.palette == 14], [1, 3, 15]
        )
        items = {(i.kind, i.icon): i for i in specs}
        for i in range(5):
            self.assertEqual(items["expanded", i].name, items["wheel", i].name)
            self.assertEqual(items["expanded", i].rect[:2], items["cell", i].rect[:2])

    def test_tile_order_and_blend_bit(self):
        file = self.root / "sheet"
        raw = bytearray(32768)
        raw[2048] = 0x21
        raw[4096] = 0x43
        file.write_bytes(raw)
        page = sheet(file)
        self.assertEqual(page[0, 128:130].tolist(), [1, 2])
        self.assertEqual(page[32, :2].tolist(), [3, 4])
        spec = next(icons())
        page[248, 56:59] = [1, 2, 0]
        palettes = np.zeros((16, 16), dtype=np.uint16)
        palettes[12, :3] = [0, 0x1F, 0x8000]
        _, data, image = decode(spec, {"FIRST/3": page}, palettes)
        self.assertEqual(data[:12], bytes([255, 0, 0, 0, 0, 0, 0, 255, 0, 0, 0, 0]))
        self.assertEqual(list(image.getchannel("A").tobytes()[:3]), [255, 255, 0])

    def test_derived_keys_are_not_observations(self):
        catalog = self.root / "work/t1-extracted/catalog"
        for page in PAGES:
            file = catalog / f"texture/BIN/ETC/{page}.img"
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_bytes(bytes([17]) * 32768)
        palette = catalog / "palette/BIN/ETC/FIRST/8.clut"
        palette.parent.mkdir(parents=True)
        palette.write_bytes(bytes([31, 0]) * 256)
        output = self.root / "result"
        rows = export(self.root, output)
        self.assertFalse(any(row["observed"] for row in rows))
        captures = output / "captures"
        keys = collect([("icons", captures)])
        self.assertEqual(
            set(keys), {p.stem for p in (output / "originals").glob("*.png")}
        )
        key = rows[0]["key"]
        with Image.open(output / "originals" / f"{key}.png") as image:
            self.assertEqual(image.getpixel((0, 0)), (255, 0, 0, 255))
        data = (captures / f"{key}.bin").read_bytes()
        self.assertFalse(measured(key, data, [captures], {}))
        (captures / f"{key}.json").write_text(json.dumps({"id": key}))
        self.assertTrue(measured(key, data, [captures], {}))
        with self.assertRaisesRegex(ValueError, "Capture mismatch"):
            measured(key, b"", [captures], {})
