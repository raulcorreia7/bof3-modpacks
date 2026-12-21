"""Prove a small artist round trip without a disc, editor or game install."""

import tempfile
import unittest
from io import BytesIO
from pathlib import Path
from zipfile import ZipFile

from PIL import Image

from faithful import catalog
from pack_writer import write_pack

from ..project import touchup
from ..workflows import png

A = "2x1-1234567890abcdef"
B = "2x1-abcdef1234567890"


class Touchup(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.project = self.root / "art"
        self.pack = self.root / "accent.pk4"
        packs = self.root / "editions/revamp/packs"
        packs.mkdir(parents=True)
        self.coverage = Image.frombytes(
            "L", (8, 4), bytes([0, 17, 127, 128, 191, 230, 250, 255]) * 4
        )
        self.light = png(Image.new("L", (2, 1), 97))
        for part, key in [("menus-01", A), ("heroes-01", B)]:
            name = f"revamp-{part}"
            source = self.root / "originals" / f"faithful-{part}"
            source.mkdir(parents=True)
            original = Image.new("RGBA", (2, 1), "red")
            original.putpixel((0, 0), (0, 0, 0, 0))
            original.save(source / f"{key}.png")
            entries = {
                "mod.toml": f'api_version=1\nid="{name}"\ntextures=true\n'.encode(),
                f"media/render/{key}.png": png(Image.new("RGB", (8, 4), "blue")),
            }
            if key == A:
                entries[f"media/coverage/{key}.png"] = png(self.coverage)
                entries[f"media/brightmaps/{key}.png"] = self.light
            write_pack(packs / f"{name}.pk4", entries)
        catalog(packs, "revamp")

    def test_selective_export_preserves_original_mask_bytes(self):
        keys = touchup.export(self.root, self.project, [B], groups=["menus"])
        self.assertEqual(keys, [A, B])
        with self.assertRaisesRegex(ValueError, "No changed"):
            touchup.pack(self.project, self.pack)
        path = self.project / f"{A}.png"
        with Image.open(path) as image:
            self.assertEqual(image.getchannel("A").tobytes(), self.coverage.tobytes())
            image.putpixel((7, 0), (42, 181, 64, 255))
            image.save(path)
        self.assertEqual(touchup.pack(self.project, self.pack), [A])
        with ZipFile(self.pack) as z:
            self.assertEqual(len(z.namelist()), 4)
            self.assertEqual(z.read(f"media/coverage/{A}.png"), png(self.coverage))
            self.assertEqual(z.read(f"media/brightmaps/{A}.png"), self.light)
            with Image.open(BytesIO(z.read(f"media/render/{A}.png"))) as render:
                self.assertEqual(render.getpixel((7, 0)), (42, 181, 64))
        with self.assertRaises(FileExistsError):
            touchup.pack(self.project, self.pack)

    def test_brightmap_only_edit_preserves_render_and_coverage(self):
        touchup.export(self.root, self.project, [A, B])
        path = self.project / "brightmaps" / f"{A}.png"
        Image.new("L", (2, 1), 0).save(path)
        self.assertEqual(touchup.pack(self.project, self.pack), [A])
        with ZipFile(self.pack) as z:
            self.assertEqual(z.read(f"media/coverage/{A}.png"), png(self.coverage))
            with Image.open(BytesIO(z.read(f"media/brightmaps/{A}.png"))) as mask:
                self.assertEqual(mask.getextrema(), (0, 0))
            with Image.open(BytesIO(z.read(f"media/render/{A}.png"))) as render:
                self.assertEqual(render.getpixel((7, 0)), (0, 0, 255))

    def test_alpha_and_new_brightmap_follow_the_edited_key(self):
        touchup.export(self.root, self.project, [A, B])
        path = self.project / f"{B}.png"
        with Image.open(path) as image:
            self.assertEqual(image.getpixel((3, 0))[3], 0)
            image.putpixel((3, 0), (255, 241, 192, 128))
            image.save(path)
        Image.new("L", (2, 1), 153).save(self.project / "brightmaps" / path.name)
        self.assertEqual(touchup.pack(self.project, self.pack), [B])
        with ZipFile(self.pack) as z:
            with Image.open(BytesIO(z.read(f"media/coverage/{B}.png"))) as mask:
                self.assertEqual(mask.getpixel((3, 0)), 128)
            with Image.open(BytesIO(z.read(f"media/brightmaps/{B}.png"))) as mask:
                self.assertEqual(mask.getpixel((1, 0)), 153)

    def test_icons_use_editable_master_and_pack_without_a_live_catalog(self):
        icons = self.root / "stage"
        (icons / "masters").mkdir(parents=True)
        image = Image.new("RGBA", (8, 4), (246, 211, 182, 193))
        image.save(icons / "masters" / f"{A}.png")
        touchup.export(self.root, self.project, [], icons=icons)
        (self.root / "editions").rename(self.root / "offline")
        touchup.pack(self.project, self.pack, include_all=True)
        with ZipFile(self.pack) as z:
            self.assertEqual(
                z.read(f"media/coverage/{A}.png"), png(image.getchannel("A"))
            )
            self.assertEqual(z.read(f"media/render/{A}.png"), png(image.convert("RGB")))

    def test_invalid_key_alpha_and_dimensions_fail_before_writing(self):
        with self.assertRaises(ValueError):
            touchup.export(self.root, self.project, ["1x1-0000000000000000"])
        touchup.export(self.root, self.project, [A])
        for image in (Image.new("RGBA", (2, 1)), Image.new("RGB", (8, 4))):
            image.save(self.project / f"{A}.png")
            with self.assertRaises(ValueError):
                touchup.pack(self.project, self.pack)
            self.assertFalse(self.pack.exists())
