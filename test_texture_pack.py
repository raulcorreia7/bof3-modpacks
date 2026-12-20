"""Check 4x texture input preparation and deterministic selectable mod packing."""

import tempfile
import tomllib
import unittest
import zipfile
from pathlib import Path

from texture_pack import main, write_rgb_png


def capture(
    root: Path, name: str, width: int, height: int, pixels: bytes, meta: str
) -> None:
    (root / f"{name}.bin").write_bytes(pixels)
    (root / f"{name}.json").write_text(meta, encoding="utf-8")


class TexturePackTest(unittest.TestCase):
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
            output = root / "out" / "mod.pk4"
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
                self.assertEqual(profile["schema_version"], 2)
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
                main(["build", str(captures), str(upscaled), str(root / "mod.pk4")]), 2
            )
            self.assertFalse((root / "mod.pk4").exists())


if __name__ == "__main__":
    unittest.main()
