"""Exercise extraction reuse independently from runtime key ownership."""

import hashlib
import json
import tempfile
import unittest
from io import BytesIO
from pathlib import Path

from PIL import Image

from pack_writer import write_pack

from ..textures import extract, index_packs


class TextureSources(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.packs = self.root / "packs"
        self.packs.mkdir()

    def test_blend_variants_remain_independent_with_matching_previews(self):
        pixels = bytes([0, 0, 0, 0, 0, 0, 0, 128, 9, 7, 5, 0])
        draws = {
            "3x1-aaaaaaaaaaaaaaaa": pixels,
            "3x1-bbbbbbbbbbbbbbbb": pixels[:-1] + bytes([255]),
            "1x3-cccccccccccccccc": pixels,
        }
        pack = self.packs / "faithful-heroes-01.pk4"
        sources = {}
        renders = {}
        for key, data in draws.items():
            source = self.root / f"{key}.bin"
            source.write_bytes(data)
            source.with_suffix(".json").write_text(json.dumps({"id": key}))
            sources[key] = source
            shape = (12, 4) if key.startswith("3x1") else (4, 12)
            image = BytesIO()
            Image.new("RGB", shape, "white").save(image, format="PNG")
            renders[f"media/render/{key}.png"] = image.getvalue()
        write_pack(pack, renders)
        out = self.root / "originals"
        extract(self.packs, sources, out)
        rows = json.loads((out / "textures.json").read_text())
        self.assertEqual(len(rows), len(draws))
        for row in rows:
            digest = hashlib.sha256(draws[row["id"]]).hexdigest()
            self.assertEqual(row["source_sha256"], digest)
        a, b, c = [out / pack.stem / f"{key}.png" for key in draws]
        self.assertEqual(a.read_bytes(), b.read_bytes())
        self.assertFalse(a.samefile(b))
        for path, size in ((a, (3, 1)), (c, (1, 3))):
            with Image.open(path) as image:
                self.assertEqual(image.size, size)
                self.assertEqual(
                    image.tobytes(), bytes([0, 0, 0, 0, 0, 0, 0, 255, 9, 7, 5, 255])
                )

    def test_index_rejects_duplicate_and_non_ascii_render_keys(self):
        first = self.packs / "faithful-heroes-01.pk4"
        second = self.packs / "faithful-heroes-02.pk4"
        key = "media/render/16x16-1234567890abcdef.png"
        write_pack(first, {key: b"A"})
        write_pack(second, {key: b"B"})
        with self.assertRaisesRegex(ValueError, "Duplicate key"):
            index_packs(self.packs)
        write_pack(second, {key.replace("16x", "1\N{FULLWIDTH DIGIT SIX}x"): b"B"})
        with self.assertRaisesRegex(ValueError, "Invalid render key"):
            index_packs(self.packs)
