"""Small synthetic captures exercise restoration without loading neural models."""

import json
import tempfile
import unittest
import zipfile
from io import BytesIO
from pathlib import Path

from PIL import Image

from faithful import catalog, package

from ..build import profile
from ..launch import select
from ..processing.networks import MODELS
from ..processing.reconstruct import edge_colors, hd, lettering, remaster
from ..processing.rework import Rework
from ..processing.treatment import Treatment
from ..revamp import convert
from ..styles import EDITIONS, edition_root
from ..verify import verify_textures


def glyph():
    image = Image.new("RGB", (8, 8), (31, 56, 71))
    for i in range(1, 7):
        image.putpixel((i, i), (211, 170, 45))
    return image


class Reconstruction(unittest.TestCase):
    def test_transparent_edges(self):
        source = Image.new("RGBA", (5, 1), (255, 0, 255, 0))
        self.assertEqual(edge_colors(source).getbbox(), None)
        source.putpixel((2, 0), (12, 57, 91, 255))
        self.assertEqual(edge_colors(source).getcolors(), [(5, (12, 57, 91))])
        self.assertEqual(source.getpixel((0, 0)), (255, 0, 255, 0))

    def test_flat(self):
        source = Image.new("RGB", (1, 3), (0, 118, 255))
        for scale in (remaster, hd, lettering):
            with self.subTest(scale=scale.__name__):
                result = scale(source)
                self.assertEqual(result.size, (4, 12))
                self.assertEqual(result.getcolors(), [(48, (0, 118, 255))])

    def test_palette_and_diagonal(self):
        source = glyph()
        result = remaster(source)
        self.assertEqual(
            {rgb for _, rgb in result.getcolors()},
            {rgb for _, rgb in source.getcolors()},
        )
        self.assertNotEqual(
            result, source.resize(result.size, Image.Resampling.NEAREST)
        )

    def test_hd_local_limits(self):
        source = Image.new("RGB", (5, 3))
        for y in range(3):
            for x in range(5):
                source.putpixel(
                    (x, y), (50 if x < 3 else 205, 200 if y < 2 else 65, 107)
                )
        output = hd(source)
        raw = source.resize(output.size, Image.Resampling.LANCZOS)
        self.assertNotEqual(raw, output)
        for y in range(output.height):
            for x in range(output.width):
                # Native sample centers are at 2, 6, 10, ... in output space.
                neighbors = [
                    source.getpixel((i, j))
                    for i in ((x - 2) // 4, (x + 2) // 4)
                    if 0 <= i < source.width
                    for j in ((y - 2) // 4, (y + 2) // 4)
                    if 0 <= j < source.height
                ]
                for value, channel in zip(
                    output.getpixel((x, y)), zip(*neighbors, strict=False), strict=True
                ):
                    self.assertLessEqual(min(channel), value)
                    self.assertLessEqual(value, max(channel))

    def test_rework_protects_glyphs_small_draws_and_solid_fills(self):
        # The protected paths must never reach an uninitialized network.
        model = Rework.__new__(Rework)
        source = glyph()
        tiny = source.crop((0, 0, 5, 8))
        solid = Image.new("RGB", (8, 8), (42, 151, 72))
        result = model.render({"font": source}, "lettering", True)
        self.assertEqual(result["font"], lettering(source))
        self.assertNotEqual(result["font"], hd(source))
        result = model.render({"tiny": tiny, "flat": solid}, "woods", False)
        self.assertEqual(result["tiny"], lettering(tiny))
        self.assertEqual(result["flat"], solid.resize((32, 32)))

    def test_converted_archives_and_previews(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            packs = edition_root(root, "faithful") / "packs"
            packs.mkdir(parents=True)
            key = "8x8-0123456789abcdef"
            member = f"media/render/{key}.png"
            source = glyph().convert("RGBA")
            source.putpixel((0, 0), (255, 0, 255, 0))
            folder = root / "originals/faithful-lettering-01"
            folder.mkdir(parents=True)
            source.save(folder / (key + ".png"))
            records = [{"id": key, "width": 8, "height": 8, "pack": folder.name}]
            (folder.parent / "textures.json").write_text(json.dumps(records))
            buffer = BytesIO()
            base = edge_colors(source).resize((32, 32), Image.Resampling.BICUBIC)
            base.save(buffer, "PNG")
            package(packs, "lettering-01", {member: buffer.getvalue()})
            package(packs, "balanced", {"profile.toml": profile("low")})
            outputs = {base.tobytes()}
            # Exercise each CPU implementation plus Rework's protected glyph path.
            tested = [e for e in EDITIONS[1:] if e not in MODELS and e != "bicubic"]
            for edition in tested:
                with self.subTest(edition=edition):
                    dest = edition_root(root, edition)
                    (dest / "packs").mkdir(parents=True)
                    engine = None
                    if edition == "rework":
                        engine = Treatment.__new__(Treatment)
                        engine.edition = edition
                        engine.network = Rework.__new__(Rework)
                    for path in packs.glob("*.pk4"):
                        convert(path, edition, dest, engine)
                    catalog(dest / "packs", edition)
                    verify_textures(root, edition)
                    ids = select(dest / "packs", "balanced", ["lettering"], edition)
                    name = edition + "-lettering-01"
                    self.assertIn(name, ids)
                    with zipfile.ZipFile(dest / "packs" / (name + ".pk4")) as archive:
                        payload = archive.read(member)
                    with (
                        Image.open(BytesIO(payload)) as runtime,
                        Image.open(
                            dest / "upscaled" / name / (key + ".png")
                        ) as preview,
                    ):
                        self.assertEqual(runtime.mode, "RGB")
                        self.assertEqual(
                            preview.convert("RGB").tobytes(), runtime.tobytes()
                        )
                        self.assertEqual(
                            preview.getchannel("A"),
                            source.getchannel("A").resize(
                                (32, 32), Image.Resampling.NEAREST
                            ),
                        )
                        outputs.add(runtime.tobytes())
            self.assertEqual(len(outputs), len(tested) + 1)
