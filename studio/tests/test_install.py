"""Installing a reviewed pack must keep its source image and neighboring keys intact."""

import json
import tempfile
import unittest
from io import BytesIO
from pathlib import Path
from zipfile import ZipFile

from PIL import Image

from faithful import catalog
from pack_writer import write_pack

from ..project.install import install
from ..verify import verify_pack


class Install(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.key = "2x2-0123456789abcdef"
        self.file = f"{self.key}.png"
        self.base = self.root / "editions/revamp"
        self.packs = self.base / "packs"
        self.packs.mkdir(parents=True)
        self.edits = self.root / "edits"
        (self.edits / "brightmaps").mkdir(parents=True)
        self.owner = self.packs / "revamp-icons-01.pk4"
        stream = BytesIO()
        Image.new("RGB", (8, 8), "blue").save(stream, "PNG")
        write_pack(
            self.owner,
            {
                "mod.toml": b'api_version=1\nid="revamp-icons-01"\ntextures=true\n',
                f"media/render/{self.file}": stream.getvalue(),
            },
        )
        catalog(self.packs, "revamp")
        self.preview = self.base / "upscaled" / self.owner.stem / self.file
        self.preview.parent.mkdir(parents=True)
        self.source = self.root / "originals/faithful-icons-01" / self.file
        self.source.parent.mkdir(parents=True)
        image = Image.new("RGBA", (2, 2), "blue")
        image.putpixel((1, 0), (0, 0, 0, 0))
        image.save(self.source)

    def test_roundtrip(self):
        original = self.source.read_bytes()
        Image.new("RGB", (8, 8), "orange").save(self.edits / self.file)
        Image.new("L", (2, 2), 129).save(self.edits / "brightmaps" / self.file)
        self.assertEqual(install(self.root, ["revamp"], self.edits), [self.owner])
        row = json.loads((self.packs / "catalog.json").read_text())["packs"][0]
        verify_pack(self.owner, row)
        self.assertEqual(original, self.source.read_bytes())
        with ZipFile(self.owner) as archive, Image.open(self.preview) as preview:
            self.assertEqual(preview.getpixel((0, 0)), (255, 165, 0, 255))
            self.assertEqual(preview.getpixel((4, 0))[-1], 0)
            self.assertEqual(
                (self.base / "brightmaps" / self.file).read_bytes(),
                archive.read(f"media/brightmaps/{self.file}"),
            )
        first = self.owner.read_bytes()
        install(self.root, ["revamp"], self.edits)
        self.assertEqual(first, self.owner.read_bytes())

    def test_reject_all_if_one_edition_fails(self):
        original = self.owner.read_bytes()
        Image.new("RGB", (8, 8), "yellow").save(self.edits / self.file)
        with self.assertRaises(ValueError):
            install(self.root, ["revamp", "hd"], self.edits)
        self.assertEqual(original, self.owner.read_bytes())
        self.assertFalse(self.preview.exists())

    def test_coverage_survives_color_only_edit(self):
        folder = self.edits / "coverage"
        folder.mkdir()
        mask = Image.new("L", (8, 8), 127)
        mask.putpixel((4, 0), 128)
        mask.save(folder / self.file)
        install(self.root, ["revamp"], self.edits)
        with Image.open(self.preview) as preview:
            self.assertEqual(preview.getpixel((0, 0))[-1], 0)
            self.assertEqual(preview.getpixel((4, 0))[-1], 255)
        edits = self.root / "color"
        edits.mkdir()
        Image.new("RGB", (8, 8), "red").save(edits / self.file)
        install(self.root, ["revamp"], edits)
        with Image.open(self.preview) as preview:
            self.assertEqual(preview.getpixel((0, 0)), (255, 0, 0, 0))
            self.assertEqual(preview.getpixel((4, 0)), (255, 0, 0, 255))
        row = json.loads((self.packs / "catalog.json").read_text())["packs"][0]
        coverage = self.base / "coverage"
        verify_pack(self.owner, row, coverage_dir=coverage)
        (coverage / self.file).write_bytes(b"corrupt")
        with self.assertRaises(ValueError):
            verify_pack(self.owner, row, coverage_dir=coverage)

    def test_reject_invalid_coverage(self):
        folder = self.edits / "coverage"
        folder.mkdir()
        for mode, size in (("RGB", 8), ("1", 8), ("L", 2)):
            Image.new(mode, (size, size)).save(folder / self.file)
            with self.assertRaisesRegex(ValueError, "4x 8-bit"):
                install(self.root, ["revamp"], self.edits)
