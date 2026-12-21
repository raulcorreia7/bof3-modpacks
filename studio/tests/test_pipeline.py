"""Round-trip an edited PNG through a single isolated mod and the launcher."""

import tempfile
import unittest
import zipfile
from io import BytesIO
from pathlib import Path

from PIL import Image

from faithful import catalog
from pack_writer import write_pack

from ..launch import select
from ..serve import build_edit
from ..styles import EDITION_INFO, EDITIONS, edition_root
from ..textures import cook


class Pipeline(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.packs = edition_root(self.root, "revamp") / "packs"
        self.packs.mkdir(parents=True)
        self.key = "2x2-0123456789abcdef"
        self.name = "revamp-party-01.pk4"
        self.entry = f"media/render/{self.key}.png"
        write_pack(
            self.packs / self.name, {"mod.toml": b"textures = true", self.entry: b"old"}
        )
        write_pack(self.packs / "revamp-balanced.pk4", {"profile.toml": b""})
        catalog(self.packs, "revamp")

    def test_select(self):
        self.assertEqual(
            select(self.packs, "balanced", ["party"], "revamp"),
            ["revamp-balanced", "revamp-party-01"],
        )
        with self.assertRaises(ValueError):
            select(self.packs, "balanced", ["missing"], "revamp")
        (self.packs / self.name).write_bytes(b"bad")
        with self.assertRaises(ValueError):
            select(self.packs, "balanced", [], "revamp")

    def test_cook(self):
        buf = BytesIO()
        Image.new("RGB", (8, 8), "red").save(buf, "PNG")
        name, archive = build_edit(self.root, "revamp", self.key, buf.getvalue())
        self.assertEqual(name, self.name)
        with (
            zipfile.ZipFile(BytesIO(archive)) as z,
            Image.open(BytesIO(z.read(self.entry))) as image,
        ):
            self.assertEqual(image.getpixel((0, 0)), (255, 0, 0))
        with zipfile.ZipFile(self.packs / self.name) as z:
            self.assertEqual(z.read(self.entry), b"old")

    def test_bad_edits(self):
        for key in (self.key, "2x2-0000000000000000"):
            with tempfile.TemporaryDirectory() as edits:
                Image.new("RGB", (2, 2)).save(Path(edits) / f"{key}.png")
                with self.assertRaises(ValueError):
                    cook(self.packs, Path(edits), self.root / "bad")
        self.assertFalse((self.root / "bad").exists())

    def test_editions(self):
        self.assertEqual(
            EDITIONS,
            (
                "faithful",
                "revamp",
                "remaster",
                "hd",
                "rework",
                "bicubic",
                "lanczos",
                "contours",
                "fusion",
                "ink",
                "silk",
                "clarity",
                "anime",
                "esrgan",
                "illustration",
                "ultrasharp",
                "ultralite",
                "anidat",
                "aniplk",
                "span",
            ),
        )
        for edition in EDITIONS:
            entry = EDITION_INFO[edition]
            self.assertEqual(entry["id"], edition)
            self.assertEqual(entry["label"].lower(), edition)
            self.assertTrue(entry["description"].strip())
            self.assertEqual(
                edition_root(self.root, edition), self.root / "editions" / edition
            )
