"""Cook authored grayscale masks through the same override checks as the launcher."""

import json
import tempfile
import unittest
import zipfile
from io import BytesIO
from pathlib import Path

from PIL import Image

from faithful import catalog
from pack_writer import write_pack

from ..launch import overlay
from ..textures import cook


def png(mode="L", size=(2, 1), color=32):
    buf = BytesIO()
    Image.new(mode, size, color).save(buf, "PNG")
    return buf.getvalue()


class BrightmapPacks(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        root = Path(folder.name)
        self.packs, self.edits, self.output = (
            root / "packs",
            root / "edits",
            root / "out",
        )
        self.packs.mkdir()
        (self.edits / "brightmaps").mkdir(parents=True)
        self.name = "faithful-map-01"
        self.file = self.name + ".pk4"
        self.key = "2x1-0123456789abcdef"
        self.mask = self.edits / "brightmaps" / f"{self.key}.png"
        self.sidecar = f"media/brightmaps/{self.key}.png"
        self.render = f"media/render/{self.key}.png"
        self.entries = {
            "mod.toml": f'api_version=1\nid="{self.name}"\ntextures=true'.encode(),
            self.render: png("RGB", (8, 4), "blue"),
            "media/render/2x1-5555555555555555.png": png("RGB", (8, 4), "green"),
            "media/brightmaps/2x1-5555555555555555.png": png(),
        }
        write_pack(self.packs / self.file, self.entries)
        catalog(self.packs)

    def override(self):
        return overlay(self.packs, [self.name], [self.output / self.file], [])

    def test_mask_only(self):
        Image.frombytes("L", (2, 1), b"\x00\xa7").save(self.mask)
        cook(self.packs, self.edits, self.output, changed_only=True)
        with self.override() as folder, zipfile.ZipFile(folder / self.file) as archive:
            for name, data in self.entries.items():
                self.assertEqual(archive.read(name), data)
            with Image.open(BytesIO(archive.read(self.sidecar))) as result:
                self.assertEqual(result.mode, "L")
                self.assertEqual(result.tobytes(), b"\x00\xa7")
        rows = json.loads((self.output / "catalog.json").read_text())["packs"]
        self.assertEqual(len(rows[0]["textures"]), 2)

    def test_combined(self):
        self.mask.write_bytes(png("1", color=1))
        (self.edits / "coverage").mkdir()
        (self.edits / "coverage" / self.mask.name).write_bytes(png("L", (8, 4), 128))
        (self.edits / self.mask.name).write_bytes(png("RGBA", (8, 4), "red"))
        cook(self.packs, self.edits, self.output, optimize=True)
        with self.override() as folder, zipfile.ZipFile(folder / self.file) as archive:
            with Image.open(
                BytesIO(archive.read(f"media/coverage/{self.mask.name}"))
            ) as result:
                self.assertEqual(result.tobytes(), bytes([128]) * 32)
            with Image.open(BytesIO(archive.read(self.render))) as result:
                self.assertEqual(result.getpixel((0, 0)), (255, 0, 0))
            with Image.open(BytesIO(archive.read(self.sidecar))) as result:
                self.assertEqual(result.mode, "L")
                self.assertEqual(result.tobytes(), b"\xff\xff")

    def test_invalid_edits(self):
        for data in (png("RGB"), png(size=(8, 4))):
            self.mask.write_bytes(data)
            with self.assertRaisesRegex(ValueError, "native-size"):
                cook(self.packs, self.edits, self.output)
        self.mask.rename(self.mask.with_name("2x1-1111111111111111.png"))
        with self.assertRaisesRegex(ValueError, "Unmapped"):
            cook(self.packs, self.edits, self.output)
        self.assertFalse(self.output.exists())

    def test_invalid_override_members(self):
        self.output.mkdir()
        for member, data in (
            (self.sidecar, png("RGB")),
            (self.sidecar, png(size=(3, 1))),
            ("media/brightmaps/2x1-1111111111111111.png", png()),
            (f"media/coverage/{self.key}.png", png()),
            (f"media/coverage/{self.key}.png", png("RGB", (8, 4))),
            ("media/coverage/2x1-1111111111111111.png", png(size=(8, 4))),
            ("other.png", png()),
        ):
            with self.subTest(member=member):
                write_pack(self.output / self.file, {**self.entries, member: data})
                with self.assertRaises(ValueError), self.override():
                    self.fail("Invalid override accepted")
