"""Source preservation checks without depending on an installed game."""

import shutil
import unittest
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch
from zipfile import ZipFile

import numpy as np
from PIL import Image

from ..artwork import icon_fidelity
from ..artwork.icon_fidelity import (
    contour_art,
    measurements,
    reconstruct,
    repaint,
    trace,
)


class Fidelity(unittest.TestCase):
    def test_trace_has_no_fringe_or_native_loss(self):
        image = Image.new("RGBA", (7, 7))
        for i in range(7):
            image.putpixel((i, i), (231, 82, 33, 255))
        result = trace(image)
        metrics = measurements(image, result)
        self.assertEqual(result.size, (28, 28))
        self.assertEqual(metrics["native_coverage_errors"], 0)
        self.assertEqual(metrics["anchor_errors"], 0)
        pixels = np.asarray(result)
        self.assertTrue(np.all(pixels[pixels[:, :, 3] > 0, :3] == (231, 82, 33)))
        self.assertTrue(np.all(pixels[:, :, 3].diagonal() >= 128))

    def test_repaint_preserves_stroke_colors_and_cutouts(self):
        for size in (8, 24):
            with self.subTest(size=size):
                source = Image.new("RGBA", (size, size))
                for i in range(size):
                    source.putpixel((i, i), (231, 82, 33, 255))
                result = repaint(source)
                pixels = np.asarray(result)
                alpha = pixels[:, :, 3]
                self.assertTrue(np.any((alpha > 0) & (alpha < 255)))
                self.assertTrue(np.all(pixels[alpha > 0, :3] == (231, 82, 33)))
                metrics = measurements(source, result)
                self.assertEqual(metrics["anchor_errors"], 0)
                self.assertEqual(metrics["native_coverage_errors"], 0)
                self.assertEqual(metrics["expected_pixels"], size * 16)
                self.assertEqual(metrics["visible_pixels"], int((alpha >= 128).sum()))

    def test_repaint_only_accepts_small_binary_4_bit_sprites(self):
        gradient = Image.frombytes("L", (8, 8), bytes(range(64)))
        for image in (
            gradient,
            Image.new("RGBA", (1, 25)),
            Image.new("RGBA", (8, 8), (1, 2, 3, 127)),
        ):
            with self.assertRaises(ValueError):
                repaint(image)

    def test_pack_and_editable_masters_share_the_selected_source(self):
        source = Image.new("RGBA", (8, 8))
        for i in range(8):
            source.putpixel((i, i), (240, 120 + i, 20, 255))
        item = "8x8-0000000000000006"
        wheel = "24x24-0000000000000000"
        rows = [
            (item, "row", 6, "item", source),
            (
                wheel,
                "wheel",
                0,
                "attack",
                source.resize((24, 24), Image.Resampling.NEAREST),
            ),
            ("8x8-0000000000000000", "row", 0, "flame", source),
        ]
        slots = {"0/1": 6, "0/2": 6}
        with (
            TemporaryDirectory() as folder,
            patch.object(icon_fidelity, "sources", return_value=rows),
            patch.object(
                icon_fidelity.item_originals, "sprite_ids", return_value=slots
            ),
        ):
            root = Path(folder)
            table = root / "work/t1-extracted/catalog/code/BIN/ETC/GAME/0.emi0"
            table.parent.mkdir(parents=True)
            table.touch()
            out = root / "default"
            report = icon_fidelity.build(root, out, editions=())
            self.assertEqual(
                [r["method"] for r in report["renders"]],
                ["repaint", "repaint", "crisp"],
            )
            row = report["renders"][0]
            for field, expected in (
                ("source_png", source),
                ("master_png", repaint(source)),
            ):
                path = out / row[field]["file"]
                self.assertEqual(
                    sha256(path.read_bytes()).hexdigest(), row[field]["sha256"]
                )
                with Image.open(path) as png:
                    self.assertEqual(png.convert("RGBA"), expected)
            master = (out / row["master_png"]["file"]).read_bytes()
            with ZipFile(out / "faithful-items.pk4") as pack:
                for slot in slots:
                    self.assertEqual(pack.read(f"media/items/{slot}.png"), master)
            previous = icon_fidelity.build(
                root, root / "previous", editions=(), extended=False
            )
            self.assertEqual(
                [r["method"] for r in previous["renders"]],
                ["repaint", "repaint", "trace"],
            )
            self.assertEqual(previous["renders"][:2], report["renders"][:2])
            self.assertEqual(
                (out / "faithful-items.pk4").read_bytes(),
                (root / "previous/faithful-items.pk4").read_bytes(),
            )
            alternate = icon_fidelity.build(
                root, root / "alternate", editions=(), contours=False
            )
            self.assertEqual({r["method"] for r in alternate["renders"]}, {"trace"})
            self.assertNotEqual(
                alternate["renders"][0]["master_png"]["sha256"],
                row["master_png"]["sha256"],
            )

            refined = icon_fidelity.build(
                root, root / "refined", editions=(), refine=True
            )
            self.assertEqual(
                [r["method"] for r in refined["renders"]],
                ["refine", "refine", "crisp"],
            )
            self.assertEqual(refined["renders"][2], report["renders"][2])
            with ZipFile(root / "refined/faithful-items.pk4") as pack:
                for slot in slots:
                    with (
                        pack.open(f"media/items/{slot}.png") as file,
                        Image.open(file) as png,
                    ):
                        self.assertEqual(
                            png.convert("RGBA"), repaint(source, refine=True)
                        )
            with self.assertRaises(ValueError):
                icon_fidelity.build(root, out, editions=(), contours=True, refine=True)

    def test_refine_preserves_samples_and_mask_including_hand_finished_bands(self):
        for size, key in (
            (8, "inventory"),
            (24, "24x24-90efc40facf9e43a"),
            (24, "24x24-6fc08df279b206b6"),
        ):
            with self.subTest(key=key):
                source = Image.new("RGBA", (size, size))
                for y in range(1, size - 1):
                    for x in range(1, size - 1):
                        color = (216, 160, 40, 255) if x <= y else (82, 66, 90, 255)
                        source.putpixel((x, y), color)
                baseline = repaint(source)
                output = icon_fidelity.refine_symbol(source, key)
                self.assertNotEqual(baseline, output)
                if size == 24:
                    self.assertNotEqual(output, repaint(source, refine=True))
                self.assertEqual(output.getchannel("A"), baseline.getchannel("A"))
                metrics = measurements(source, output)
                self.assertEqual(metrics["anchor_errors"], 0)
                self.assertEqual(metrics["native_coverage_errors"], 0)

    def test_crisp_keeps_traced_coverage_and_neighbouring_atlas_cells(self):
        cell = Image.new("RGBA", (16, 16))
        for i in range(16):
            cell.putpixel((i, i), (255, 100, 26, 255))
            cell.putpixel((15 - i, i), (97, 165, 221, 255))
        single = reconstruct(cell, "cell")
        detail = icon_fidelity.repaint_details(cell, "unused", "cell", single)
        self.assertNotEqual(detail.tobytes(), single.tobytes())
        for kind, size, offset in [
            ("expanded", (20, 17), (0, 0)),
            ("atlas", (128, 32), (40, 16)),
        ]:
            with self.subTest(kind=kind):
                source = Image.new("RGBA", size, "red")
                source.paste(cell, offset)
                traced = reconstruct(source, kind)
                result = icon_fidelity.repaint_details(source, "unused", kind, traced)
                expected = traced.copy()
                expected.paste(detail, tuple(4 * x for x in offset))
                self.assertEqual(result.tobytes(), expected.tobytes())
                self.assertEqual(
                    result.getchannel("A").tobytes(), traced.getchannel("A").tobytes()
                )
                metrics = measurements(source, result)
                self.assertEqual(metrics["anchor_errors"], 0)
                self.assertEqual(metrics["native_coverage_errors"], 0)

    def test_crisp_only_changes_embedded_label(self):
        source = Image.new("RGBA", (32, 16), "navy")
        for i in range(8):
            source.putpixel((4 + i, 6 + i), (255, 200, 40, 255))
        traced = reconstruct(source, "panel")
        result = icon_fidelity.repaint_details(
            source, "32x16-c65a2f54087492bb", "panel", traced
        )
        self.assertNotEqual(result.tobytes(), traced.tobytes())
        region = (16, 24, 108, 56)
        result.paste(traced.crop(region), region)
        self.assertEqual(result.tobytes(), traced.tobytes())

    def test_uv_overrun_isolated_from_command(self):
        source = Image.new("RGBA", (18, 16), "red")
        source.paste("blue", (16, 0, 18, 16))
        result = reconstruct(source, "expanded")
        self.assertEqual(result.getpixel((63, 24)), (255, 0, 0, 255))
        self.assertEqual(result.getpixel((71, 24)), (0, 0, 255, 255))

    def test_measure_binary_renderer_threshold(self):
        source = Image.new("RGBA", (1, 1), "white")
        image = trace(source)
        image.putalpha(127)
        self.assertEqual(measurements(source, image)["native_coverage_errors"], 1)
        image.putalpha(128)
        self.assertEqual(measurements(source, image)["native_coverage_errors"], 0)

    @unittest.skipUnless(shutil.which("rsvg-convert"), "librsvg required for contours")
    def test_contour_masters_are_disjoint_and_keyed(self):
        masters = contour_art()
        self.assertEqual(len(masters), 15)
        self.assertEqual(len({key for key, _, _ in masters.values()}), 15)
        for (kind, _), (key, tile, source) in masters.items():
            size = 8 if kind == "row" else 24
            self.assertRegex(key, rf"^{size}x{size}-[0-9a-f]{{16}}$")
            self.assertEqual(tile.size, (size * 4, size * 4))
            self.assertTrue(tile.getbbox())
            self.assertEqual(len(source["sha256"]), 64)
        # A rounded end on the adjoining fishing rod must stay out of the lure.
        self.assertIsNone(masters["row", 20][1].crop((28, 0, 32, 12)).getbbox())
