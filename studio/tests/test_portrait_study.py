"""Registration, palette and crop invariants for the optional portrait finishing pass."""

import shutil
import tempfile
import unittest
from pathlib import Path
from zipfile import ZipFile

from PIL import Image, ImageDraw

from studio.artwork.details import ART, raster, tile
from studio.artwork.portrait_study import (
    PORTRAITS,
    SIZE,
    SOURCE,
    anchor,
    finish,
    preview,
    read_pack,
    shop_crop,
    shop_key,
)


class PortraitStudyTests(unittest.TestCase):
    def setUp(self):
        self.native = Image.new("RGBA", (40, 48), "#875d34")
        self.sources = {name: Image.new("RGB", SIZE, "#875d34") for name in SOURCE}

    def test_optional_inputs_render_just_the_portrait_keys(self):
        from studio.processing.treatment import Treatment
        from studio.styles import pack_path

        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        pack = pack_path(root, "faithful", "portraits")
        pack.parent.mkdir(parents=True)
        originals = root / "originals" / pack.stem
        originals.mkdir(parents=True)
        name = "40x48-0123456789abcdef"
        self.native.save(originals / f"{name}.png")
        with ZipFile(pack, "w") as archive:
            archive.writestr(f"media/render/{name}.png", b"membership only")
        drawn = read_pack(root, "revamp")
        expected = Treatment("revamp").render({name: self.native}, "portraits")
        self.assertEqual(list(drawn), [name])
        self.assertEqual(drawn[name].tobytes(), expected[name].tobytes())
        self.assertFalse((root / "editions/revamp").exists())
        with self.assertRaises(FileNotFoundError):
            read_pack(root, "rework")

    def test_shop_is_aligned_to_native_offsets(self):
        self.native.putpixel((3, 5), (100, 70, 50, 255))
        self.native.putpixel((38, 44), (15, 50, 60, 255))
        shop = shop_crop(self.native)
        self.assertEqual(shop.size, (36, 40))
        self.assertEqual(shop.getpixel((0, 0)), self.native.getpixel((3, 5)))
        self.assertEqual(shop.getpixel((35, 39)), self.native.getpixel((38, 44)))
        self.assertEqual(shop_key(self.native, {"shop": shop}), "shop")
        nearest = Image.Resampling.NEAREST
        enlarged = shop_crop(self.native.resize(SIZE, nearest), 4)
        self.assertEqual(enlarged, shop.resize((144, 160), nearest))
        with self.assertRaises(ValueError):
            shop_key(self.native, {"a": shop, "b": shop})
        with self.assertRaises(ValueError):
            shop_key(self.native, {})

    def test_anchor_bounds_model_correction(self):
        dark = Image.new("RGB", SIZE, "black")
        light = Image.new("RGB", SIZE, "white")
        self.assertEqual(anchor(dark, light).getextrema(), ((27, 27),) * 3)
        self.assertEqual(anchor(light, dark).getextrema(), ((228, 228),) * 3)

    def test_repeated_builds_keep_clean_colors_and_coverage(self):
        ink = Image.new("RGBA", SIZE)
        with self.assertRaises(ValueError):
            finish(self.native, self.sources, ink)
        ImageDraw.Draw(ink).point((60, 65), "white")
        result = finish(self.native, self.sources, ink)
        self.assertEqual(result["finished"].getpixel((60, 65)), (255,) * 3)
        self.assertEqual(result["finished"].getpixel((61, 65)), (135, 93, 52))
        self.sources["rework"] = result["finished"]
        self.assertEqual(
            finish(self.native, self.sources, ink)["finished"], result["finished"]
        )
        self.native.putpixel((15, 16), (0, 0, 0, 0))
        coverage = preview(result["finished"], self.native).getchannel("A")
        self.assertEqual(coverage.getpixel((60, 65)), 0)
        self.assertEqual(coverage.getpixel((64, 65)), 255)
        self.assertEqual(result["finished"].mode, "RGB")

    @unittest.skipUnless(shutil.which("rsvg-convert"), "requires librsvg")
    def test_each_unique_character_has_one_registered_layer(self):
        sheet = raster(ART / "portrait-ink.svg")
        self.assertEqual(sheet.size, (2560, 2304))
        for index in range(12):
            layer = tile(sheet, index % 4 * 160, index // 4 * 192, *SIZE)
            if index == 9:
                self.assertIsNone(layer.getbbox())
                continue
            self.assertIn(index, PORTRAITS)
            self.assertIsNotNone(layer.getbbox())
            left, top, right, bottom = layer.getbbox()
            self.assertTrue(left > 0 and top > 0 and right < 160 and bottom < 192)
