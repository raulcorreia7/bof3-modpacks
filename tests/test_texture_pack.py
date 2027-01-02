# SPDX-License-Identifier: LicenseRef-MITNC-1.0
"""Check 4x texture input preparation and deterministic selectable mod packing."""

import sys
import tempfile
import tomllib
import unittest
import zipfile
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parent.parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from texture_pack import main, padded_pixels, write_rgb_png, write_texture_set


def capture(
    root: Path, name: str, width: int, height: int, pixels: bytes, meta: str
) -> None:
    (root / f"{name}.bin").write_bytes(pixels)
    (root / f"{name}.json").write_text(meta, encoding="utf-8")


class TexturePackTest(unittest.TestCase):
    def test_selectable_texture_set_includes_manifest_in_limit(self):
        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder) / "tiles.zip"
            files = {f"media/render/1x1-{n:016x}.rgba": bytes(64) for n in range(999)}
            write_texture_set(out, "tiles", "Tiles", "Test", files)
            with zipfile.ZipFile(out) as archive:
                manifest = tomllib.loads(archive.read("mod.toml").decode())
                self.assertTrue(manifest["textures"] and manifest["default_enabled"])
                self.assertEqual(len(archive.infolist()), 1000)
            files["media/materials/render.toml"] = b"schema = 1"
            with self.assertRaisesRegex(ValueError, "1000-entry"):
                write_texture_set(out, "tiles", "Tiles", "Test", files)

    def test_padding_uses_row_major_ties_across_both_axes(self):
        def nearest(colors, seeds, width, i):
            if not seeds:
                return bytes(3)

            def distance(j):
                return abs(i % width - j % width) + abs(i // width - j // width)

            return colors[min(seeds, key=distance)][:3]

        for width, height in ((3, 3), (2, 4), (5, 1), (1, 5)):
            cells = range(width * height)
            colors = [bytes((i, 2 * i, 3 * i, 255 - 51 * (i % 6))) for i in cells]
            for mask in range(1 << len(cells)):
                seeds = [i for i in cells if mask & (1 << i)]
                data = b"".join(colors[i] if i in seeds else bytes(4) for i in cells)
                rgb = b"".join(nearest(colors, seeds, width, i) for i in cells)
                expected = (width, height, rgb)
                self.assertEqual(padded_pixels(width, height, data), expected)
                with patch.dict("sys.modules", numpy=None):
                    self.assertEqual(padded_pixels(width, height, data), expected)

    def test_padding_validates_rgba_extent(self):
        with self.assertRaisesRegex(ValueError, "2x3 RGBA"):
            padded_pixels(2, 3, bytes(23))

    def test_prepare_and_build(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            captures = root / "captures"
            inputs = root / "inputs"
            upscaled = root / "upscaled"
            captures.mkdir()
            upscaled.mkdir()
            name = "2x2-0123456789abcdef"
            # One transparent pixel must take a neighbouring colour in the padded RGB input.
            pixels = bytes([255, 0, 0, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 0, 255])
            meta = (
                '{"id":"2x2-0123456789abcdef","width":2,"height":2,'
                '"page_x":960,"page_y":0,"bpp":0,"clut":30720}\n'
            )
            capture(captures, name, 2, 2, pixels, meta)
            self.assertEqual(main(["prepare", str(captures), str(inputs)]), 0)
            self.assertIn(name, (inputs / "selection.json").read_text(encoding="utf-8"))
            write_rgb_png(upscaled / f"{name}.png", 8, 8, bytes([10, 20, 30]) * 64)
            output = root / "out" / "mod.zip"
            args = [
                "build",
                str(captures),
                str(upscaled),
                str(output),
                "--selection",
                str(inputs / "selection.json"),
                "--mod-id",
                "test-textures",
            ]
            self.assertEqual(main(args), 0)
            with zipfile.ZipFile(output) as archive:
                names = archive.namelist()
                self.assertIn(f"media/render/{name}.png", names)
                manifest = tomllib.loads(archive.read("mod.toml").decode())
                self.assertEqual(manifest["id"], "test-textures")
                self.assertIs(manifest["textures"], True)
                profile = tomllib.loads(archive.read("profile.toml").decode())
                self.assertEqual(profile["schema_version"], 1)
                self.assertNotIn("video", profile)
                self.assertEqual(
                    profile["display"]["resolution"],
                    {"internal_res": 2, "aspect": "display", "widescreen": "auto"},
                )
                self.assertEqual(
                    profile["display"]["rendering"],
                    {
                        "aa": "off",
                        "texture_filter": "nearest",
                        "texture_scale": "4x",
                        "texture_policy": "all",
                        "precise_geometry": True,
                    },
                )
                self.assertEqual(
                    profile["display"]["filters"],
                    {
                        "post_aa": "off",
                        "output_filter": "bicubic",
                        "display_effect": "off",
                    },
                )
                self.assertEqual(
                    profile["display"]["color"],
                    {"color_24bit": True, "dither": "deband", "chroma_smooth": True},
                )
                textures = tomllib.loads(archive.read("textures.toml").decode())
                self.assertEqual(textures["textures"][0]["page_x"], 960)

    def test_rejects_wrong_scale(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            captures = root / "captures"
            upscaled = root / "upscaled"
            captures.mkdir()
            upscaled.mkdir()
            name = "2x2-0123456789abcdef"
            capture(captures, name, 2, 2, bytes(16), "{}")
            write_rgb_png(upscaled / f"{name}.png", 2, 2, bytes(12))
            self.assertEqual(
                main(["build", str(captures), str(upscaled), str(root / "mod.zip")]), 2
            )
            self.assertFalse((root / "mod.zip").exists())


if __name__ == "__main__":
    unittest.main()
