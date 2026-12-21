"""Exact indexed color proofs for battle spell uploads."""

import gzip
import hashlib
import json
import struct
import tempfile
import unittest
from collections import defaultdict
from io import BytesIO
from pathlib import Path
from zipfile import ZipFile

import numpy as np
from PIL import Image

from faithful import catalog
from pack_writer import write_pack
from terrain_faithful import capture, rgba

from ..artwork import palettes
from ..project import spell_palettes as spells


class SpellPaletteTests(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        self.folder = self.root / "work/spell-draws"
        raw = self.folder / "spells"
        raw.mkdir(parents=True)
        self.words = np.zeros(256, "<u2")
        self.words[17:20] = [31, 31, 992]
        self.colors = rgba(self.words[:, None])[:, 0]
        self.data = self.colors[[17, 18, 19, 0]].reshape(1, 4, 4)
        self.data[0, :3, 3] = 255
        self.key = capture(raw, self.data, 896, 506)
        digest = hashlib.sha256(self.data.tobytes()).hexdigest()
        self.owners = {self.key: {"source_sha256": digest}}
        self.ref = {
            "bpp": 0,
            "clut": 506 * 64 + 1,
            "page_x": 896,
            "page_y": 256,
            "slots": [1],
            "paletteSlot": 2,
            "exampleUV": [4, 2],
        }
        self.cast = {
            "id": 40,
            "name": "Enlighten",
            "archive": "BIN/BMAGIC/MAGIC040.EMI",
            "draws": {self.key: self.ref},
        }
        self.index = {
            "version": 1,
            "casts": [self.cast],
            "draws": {self.key: {"sha256": digest}},
        }
        self.archive = self.root / "work/t1-extracted/disc" / self.cast["archive"]
        self.archive.parent.mkdir(parents=True)
        self.upload()

    def upload(self, other=0):
        # The second upload overwrites the first in the right-hand 4-bit page.
        block = np.zeros((2, 32, 32), "<u2")
        block[0, 2, 1] = 0x0321
        block[0, 2, 3] = other
        header = bytearray(2048)
        header[0] = 3
        header[8:16] = b"MATH_TBL"
        for slot in (0, 1):
            struct.pack_into("<II4xH", header, 16 * (slot + 1), 4096, 0x1C080200, 3)
        struct.pack_into("<II4xH", header, 48, 512, 0x80036C00, 0)
        data = header + bytes(4096) + block.tobytes() + self.words.tobytes()
        self.archive.write_bytes(data)
        self.cast["archiveSha256"] = hashlib.sha256(data).hexdigest()

    def rows(self):
        (self.folder / "index.json").write_text(json.dumps(self.index))
        return [
            r
            for group in spells.bindings(self.root, self.folder, self.owners).values()
            for r in group
        ]

    def test_exact_bank_stp_and_duplicate_color_indices(self):
        (row,) = self.rows()
        self.assertEqual(row["offset"], 16)
        self.assertEqual(row["indices"], "01020300")
        self.assertIn("spellSTP", row)
        indices = palettes.key_indices(row, self.colors, self.owners)
        np.testing.assert_array_equal(indices, [[17, 18, 19, 16]])
        np.testing.assert_array_equal(self.colors[:, 3], 0)
        with self.assertRaisesRegex(ValueError, "Stale palette"):
            palettes.key_indices({**row, "spellSTP": "0000"}, self.colors, self.owners)
        with self.assertRaisesRegex(ValueError, "Invalid spell bank"):
            palettes.key_indices({**row, "spellSTP": "01"}, self.colors, self.owners)

    def test_ambiguous_window_or_incorrect_selector(self):
        self.upload(0x0312)
        self.assertEqual(self.rows(), [])
        self.upload(0x0321)
        self.assertEqual(len(self.rows()), 1)
        for change in (
            {"clut": 506 * 64},
            {"page_x": 832},
            {"slots": [0]},
            {"exampleUV": [3, 2]},
            {"paletteSlot": 0},
        ):
            self.cast["draws"][self.key] = {**self.ref, **change}
            self.assertEqual(self.rows(), [])

    def test_coverage_change_and_inconsistent_stp_are_rejected(self):
        indices = np.array([[1, 1, 0]], np.uint8)
        raw = self.colors[indices + 16]
        raw[0, 2, 3] = 255
        self.assertIsNone(
            spells.placement(
                indices,
                np.ones_like(indices) * 2,
                raw,
                self.colors[16:32],
                {**self.ref, "exampleUV": [0, 0]},
            )
        )
        page = np.zeros((1, 128), "<u2")
        page[0, 64] = 0x011
        raw[0, 2, 3] = 0
        raw[0, 0, 3] = 255
        result = spells.capture(
            "3x1-0000000000000000",
            raw.tobytes(),
            {**self.ref, "exampleUV": [0, 0]},
            page,
            np.ones_like(page) * 2,
            self.colors,
            self.cast,
        )
        self.assertIsNone(result)

    def test_8_bit_window_does_not_wrap(self):
        page = np.array([[0x3412] * 128], "<u2")
        ids, owners = spells.window(page, np.ones_like(page), 896, 8)
        self.assertEqual(ids.shape, (1, 128))
        self.assertEqual(ids.shape, owners.shape)
        np.testing.assert_array_equal(ids[0, :4], [18, 52, 18, 52])

    def test_cooked_spell_preserves_equal_rgb_in_a_different_slot(self):
        slug = "bmagic_magic040_slot2"
        request = {
            "id": slug,
            "words": self.words.tolist(),
            "sha256": hashlib.sha256(self.words.tobytes()).hexdigest(),
            "edition": "faithful",
        }
        folder = self.root / "palettes"
        (folder / "files").mkdir(parents=True)
        (folder / "bindings").mkdir()
        (folder / "files" / (slug + ".json")).write_bytes(
            palettes.encode(request, self.words.tolist(), "json")
        )
        (folder / "bindings" / (slug + ".json.gz")).write_bytes(
            gzip.compress(json.dumps(self.rows()).encode())
        )
        pack = "faithful-spells-01"
        png = f"media/render/{self.key}.png"
        dest = self.root / "editions/faithful/packs"
        dest.mkdir(parents=True)
        buffer = BytesIO()
        Image.new("RGB", (16, 4), "red").save(buffer, format="PNG")
        write_pack(
            dest / (pack + ".pk4"),
            {
                "mod.toml": f'api_version=1\nid="{pack}"\ntextures=true'.encode(),
                png: buffer.getvalue(),
            },
        )
        catalog(dest, "faithful")
        (self.root / "originals").mkdir()
        (self.root / "originals/textures.json").write_text(
            json.dumps([{"id": self.key, "pack": pack, **self.owners[self.key]}])
        )
        request["words"][17] = 992
        with (
            ZipFile(BytesIO(palettes.build(self.root, request))) as output,
            ZipFile(BytesIO(output.read("packs/" + pack + ".pk4"))) as archive,
            Image.open(BytesIO(archive.read(png))) as image,
        ):
            result = np.asarray(image.convert("RGB"))
        np.testing.assert_array_equal(result[:, :4], np.tile([0, 255, 0], (4, 4, 1)))
        np.testing.assert_array_equal(result[:, 4:], np.tile([255, 0, 0], (4, 12, 1)))

    def test_sample_links_follow_replayed_ids_and_portable_manifest(self):
        self.index["casts"].append({**self.cast, "id": 80})
        self.cast["ids"] = [40, 50]
        path = self.folder / "spells" / (self.key + ".bin")
        dst = self.root / "source.bin"
        path.rename(dst)
        (self.root / "sources.json").write_text(json.dumps({self.key: dst.name}))
        rows = self.rows()
        links = defaultdict(list)
        record = {
            "id": "bmagic_magic040_slot2",
            "words": self.words.tolist(),
            "load": "0x80036c00",
        }
        samples = spells.samples(record, rows, links)
        self.assertEqual(len(samples), 2)
        self.assertIn("#080", samples[1]["name"])
        self.assertEqual(set(links), {"40", "80"})
        link = links["80"][0]
        self.assertEqual(link["index"], 17)
        self.assertEqual(link["clut"], [16, 506])
        self.assertEqual(link["uv"], [4, 2])
        self.assertEqual(link["sample"], 1)
        self.assertEqual(link["slot"], 1)
        dst.write_bytes(bytes(16))
        with self.assertRaisesRegex(ValueError, "Stale spell draw"):
            self.rows()
        self.archive.write_bytes(b"stale")
        with self.assertRaisesRegex(ValueError, "Stale spell archive"):
            self.rows()
