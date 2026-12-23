"""Index fidelity, STP handling and end-to-end catalog replacement invariants."""

import gzip
import hashlib
import json
import os
import tempfile
import unittest
from io import BytesIO
from pathlib import Path
from zipfile import ZipFile

import numpy as np
from PIL import Image

from faithful import catalog
from pack_writer import write_pack
from terrain_faithful import capture, rgba

from ..artwork import palettes
from ..launch import overlay


def example():
    words = [0, 0x8000, 31, 31, 0x801F, 0x7FFF, 0xFFFF, 992] + [0] * 8
    raw = np.asarray(words, "<u2").tobytes()
    return {
        "id": "test_slot8",
        "words": words,
        "sha256": hashlib.sha256(raw).hexdigest(),
    }


class BrowserIndex(unittest.TestCase):
    def test_reordered_font_captures_keep_sample_links(self):
        cell = {"page_x": 960, "page_y": 0, "bpp": 0, "clut": 0x7800}
        rows = [dict(cell, id="b"), dict(cell, id="a", clut=0x780F)]
        rows.extend(
            [dict(cell, id="off", clut=0x7810), dict(cell, id="alt", page_y=256)]
        )
        self.assertEqual(palettes.font_sources(rows), [rows[1], rows[0]])
        self.assertEqual(palettes.font_sources(reversed(rows)), [rows[1], rows[0]])

    def details(self, index):
        with tempfile.TemporaryDirectory() as folder:
            output = Path(folder)
            palettes.browser_index(output, index)
            metadata = json.loads((output / "swatches.json").read_bytes())
            self.assertFalse((output / "index.js").exists())
            self.assertEqual(metadata["details"], {})
            self.assertEqual(metadata["editions"], index["editions"])
            for summary, original in zip(
                metadata["records"], index["records"], strict=True
            ):
                self.assertEqual(summary["id"], original["id"])
                self.assertEqual(summary["size"], len(original["words"]))
                self.assertFalse({"words", "samples", "usage"} & summary.keys())
                digest = summary["detail"]
                payload = (output / "records" / f"{digest}.json").read_text()
                self.assertEqual(hashlib.sha256(payload.encode()).hexdigest(), digest)
                row = json.loads(payload)
                self.assertEqual(row, original)
                yield row

    def test_examples_are_not_embedded_in_browser_list(self):
        row = dict(example(), usage={"2": 1}, samples=[{"key": "sample"}])
        blank = dict(example(), id="blank_slot1", words=[0] * 16, usage={}, samples=[])
        index = {"records": [row, blank], "editions": {"revamp": "Revamp"}}
        self.assertEqual(list(self.details(index)), [row, blank])

    @unittest.skipUnless(os.getenv("BOF3_MODPACKS_ROOT"), "requires a Studio library")
    def test_real_browser_samples_match_original_keys(self):
        root = Path(os.environ["BOF3_MODPACKS_ROOT"]).expanduser()
        index = json.loads((root / "palettes/index.json").read_bytes())
        textures = json.loads((root / "originals/textures.json").read_bytes())
        owners = {item["id"]: item for item in textures}
        count = 0
        for row in self.details(index):
            colors = rgba(np.asarray(row["words"], "<u2").reshape(-1, 1))[:, 0]
            for sample in row["samples"]:
                palettes.key_indices(sample, colors, owners)
                count += 1
        self.assertGreater(count, 0)


class Interchange(unittest.TestCase):
    def test_roundtrip(self):
        record = example()
        for kind in palettes.TYPES:
            with self.subTest(kind=kind):
                data = palettes.encode(record, record["words"], kind)
                self.assertEqual(palettes.decode(record, data, kind), record["words"])
        clut = palettes.encode(record, record["words"], "clut")
        self.assertEqual(clut[:8], b"\x00\x00\x00\x80\x1f\x00\x1f\x00")
        with Image.open(
            BytesIO(palettes.encode(record, record["words"], "png"))
        ) as image:
            self.assertEqual(image.getpixel((0, 0)), (0, 0, 0, 0))
            self.assertEqual(image.getpixel((1, 0)), (0, 0, 0, 255))

    def test_flags(self):
        self.assertEqual(palettes.recolor(0, (0, 0, 0)), 0)
        self.assertEqual(palettes.recolor(0, (0, 0, 0), 255), 32768)
        self.assertEqual(palettes.recolor(32768, (0, 255, 0)), 0x83E0)
        self.assertEqual(palettes.recolor(65535, (0, 255, 0), 0), 0)
        for word in range(65536):
            self.assertEqual(palettes.recolor(word, palettes.rgb(word)), word)

    def test_uploaded_stp_marks_only_nonzero_indices_in_stride(self):
        words = [0] * 96
        words[33] = words[64] = 31
        tile = np.array([[0, 1, 2, 32]], np.uint8)
        colors = rgba(np.asarray(words, "<u2").reshape(-1, 1))[:, 0]
        native = colors[tile + 32]
        battle = native.copy()
        battle[0, 1:3, 3] = 255
        hashes = {}
        owners = {}
        for pixels in (native, battle):
            with tempfile.TemporaryDirectory() as output:
                key = capture(Path(output), pixels, 320, 483)
            digest = hashlib.sha256(pixels.tobytes()).hexdigest()
            owners[key] = hashes[(4, 1, digest)] = {"id": key, "source_sha256": digest}
        rows = palettes.bindings({"words": words}, [(32, tile, "Actor 10", 32)], hashes)
        self.assertEqual([r.get("upload") for r in rows], [None, 32])
        for row in rows:
            decoded = palettes.key_indices(row, colors, owners)
            np.testing.assert_array_equal(decoded, tile + 32)
        with self.assertRaisesRegex(ValueError, "Stale"):
            palettes.key_indices({**rows[1], "upload": 0}, colors, owners)
        np.testing.assert_array_equal(colors[tile + 32], native)

    def test_shared_script_alias_requires_same_indices_for_sheet_links(self):
        record = {
            "id": "area_slot6",
            "load": "0x80035800",
            "words": [31] * 32,
            "samples": [],
        }
        tile = np.array([[1, 2]], np.uint8)
        digest = hashlib.sha256(rgba(np.array([[31, 31]], "<u2")).tobytes()).hexdigest()
        hashes = {(2, 1, digest): {"id": "test"}}
        candidates = [(0, tile, "Actor 10"), (0, tile, "Actor 11")]
        rows = palettes.bindings(record, candidates, hashes)
        sheets = {"a": (10, "First"), "b": (11, "Second"), "c": (12, "Unrelated")}
        links = dict(palettes.sheet_links(record, rows, sheets))
        self.assertEqual(links, {"a": ["area_slot6", 0], "b": ["area_slot6", 0]})
        self.assertEqual(record["character"], "First, Second")
        self.assertFalse(
            palettes.bindings(record, candidates + [(16, tile, "Actor 12")], hashes)
        )

    def test_invalid_import(self):
        record = example()
        other = palettes.document({**record, "id": "another_slot1"}, record["words"])
        with self.assertRaises(ValueError):
            palettes.decode(record, json.dumps(other).encode(), "json")
        for kind, raw in (
            ("clut", b"\x01"),
            ("pal", b"JASC-PAL\n0100\n16"),
            ("gpl", b"GIMP Palette\n1 2 3"),
        ):
            with self.assertRaises(ValueError):
                palettes.decode(record, raw, kind)


class Overrides(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        record = example()
        self.words = record["words"]
        self.request = {**record, "edition": "faithful", "words": self.words.copy()}
        self.request["words"][2] = 992
        files = self.root / "palettes/files"
        files.mkdir(parents=True)
        for kind in palettes.TYPES:
            (files / f"test_slot8.{kind}").write_bytes(
                palettes.encode(record, self.words, kind)
            )
        self.raw = np.asarray(self.words, dtype="<u2")
        self.indices = np.array([[2, 3]], np.uint8)
        pixels = rgba(self.raw[self.indices])
        self.key = capture(self.root, pixels, 320, 483)
        pack = "faithful-icons-01"
        owner = {
            "id": self.key,
            "pack": pack,
            "width": 2,
            "height": 1,
            "source_sha256": hashlib.sha256(pixels.tobytes()).hexdigest(),
        }
        self.hashes = {(2, 1, owner["source_sha256"]): owner}
        original = self.root / "originals/textures.json"
        original.parent.mkdir()
        original.write_text(json.dumps([owner]))
        binding = self.root / "palettes/bindings/test_slot8.json.gz"
        binding.parent.mkdir()
        rows = palettes.bindings(record, [(0, self.indices, "test")], self.hashes)
        binding.write_bytes(gzip.compress(json.dumps(rows).encode()))
        self.packs = self.root / "editions/faithful/packs"
        self.packs.mkdir(parents=True)
        image = BytesIO()
        Image.new("RGB", (8, 4), "red").save(image, format="PNG")
        self.name = pack
        self.archive = self.packs / (pack + ".pk4")
        write_pack(
            self.archive,
            {
                "mod.toml": f'api_version=1\nid="{pack}"\ntextures=true'.encode(),
                f"media/render/{self.key}.png": image.getvalue(),
            },
        )
        catalog(self.packs, "faithful")

    def test_exact_slot_replacement(self):
        before = self.archive.read_bytes()
        zip_bytes = palettes.build(self.root, self.request)
        self.assertEqual(zip_bytes, palettes.build(self.root, self.request))
        dest = self.root / self.archive.name
        with ZipFile(BytesIO(zip_bytes)) as bundle:
            dest.write_bytes(bundle.read("packs/" + self.archive.name))
        with (
            overlay(self.packs, [self.name], [dest], []) as mounted,
            ZipFile(mounted / dest.name) as z,
            Image.open(BytesIO(z.read(f"media/render/{self.key}.png"))) as result,
        ):
            self.assertEqual(result.getpixel((0, 0)), (0, 255, 0))
            self.assertEqual(result.getpixel((4, 0)), (255, 0, 0))
        self.assertEqual(before, self.archive.read_bytes())

    def test_ambiguous_indices_are_excluded(self):
        candidates = [(0, self.indices, "a"), (0, self.indices[:, ::-1], "b")]
        self.assertEqual(palettes.bindings(example(), candidates, self.hashes), [])

    def test_invalid_requests(self):
        for value in (0, 0x8000, 0x801F, True, -1, 65536):
            words = self.words.copy()
            words[2] = value
            with self.assertRaises(ValueError):
                palettes.build(self.root, {**self.request, "words": words})
        for patch in (
            {"id": "../foo"},
            {"id": "unknown_slot1"},
            {"words": self.words},
            {"edition": "bad"},
            {"sha256": "stale"},
            {"extra": 1},
        ):
            with self.assertRaises(ValueError):
                palettes.build(self.root, {**self.request, **patch})
