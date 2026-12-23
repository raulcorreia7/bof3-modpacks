"""Check font coverage, profile limits and the private pack boundary."""

import hashlib
import os
import subprocess
import sys
import tempfile
import tomllib
import unittest
import zipfile
from io import BytesIO
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from build import build_remaster
from remaster import (
    FIRST,
    FONT_OFFSET,
    PAGE_SIZE,
    ROOT,
    generate,
    glyph_cells,
    sharpen_font,
)


class RemasterTest(unittest.TestCase):
    def test_standalone_archive(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            build_remaster(root)
            with zipfile.ZipFile(root / "remaster.zip") as archive:
                self.assertEqual(
                    archive.namelist(),
                    [
                        "LICENSE",
                        "README.md",
                        "mods/remaster.pk4",
                        "pack_writer.py",
                        "remaster.py",
                        "remaster/light.toml",
                        "remaster/mod.toml",
                        "remaster/profile.toml",
                    ],
                )
                with zipfile.ZipFile(
                    BytesIO(archive.read("mods/remaster.pk4"))
                ) as profile:
                    self.assertEqual(profile.namelist(), ["mod.toml", "profile.toml"])
                    for name in profile.namelist():
                        self.assertEqual(
                            profile.read(name), (ROOT / "remaster" / name).read_bytes()
                        )
                archive.extractall(root)
            subprocess.run(
                [sys.executable, "-E", "-s", "remaster.py", "--help"],
                cwd=root,
                check=True,
                stdout=subprocess.DEVNULL,
            )

    def test_font_tiles(self):
        page = bytes(range(256)) * (PAGE_SIZE // 256)
        result = sharpen_font(page)
        self.assertNotEqual(page, result)
        cells = list(glyph_cells())
        self.assertEqual(len(set(cells)), 73 + 71 + 45 + 10)
        pixels = {
            (x, y)
            for u, v, h in cells
            for x in range(u, u + 8)
            for y in range(v, v + h)
        }
        for i, (before, after) in enumerate(zip(page, result, strict=True)):
            tile, index = divmod(i, 2048)
            row, column = divmod(index, 64)
            x = (tile % 2) * 128 + column * 2
            y = (tile // 2) * 32 + row
            if (x, y) not in pixels:
                self.assertEqual(before, after)
                continue
            for shift in (0, 4):
                ink = (before >> shift) & 15
                expected = ink - 1 if 2 <= ink <= 4 else ink
                self.assertEqual((after >> shift) & 15, expected)

    def test_profiles(self):
        for name, scale, texture in (("profile", 2, "2x"), ("light", 1, "off")):
            recipe = ROOT / "remaster" / f"{name}.toml"
            config = tomllib.loads(recipe.read_text(encoding="utf-8"))
            self.assertEqual(config["schema_version"], 1)
            resolution = config["display"]["resolution"]
            rendering = config["display"]["rendering"]
            self.assertEqual(resolution["internal_res"], scale)
            self.assertEqual(resolution["aspect"], "display")
            self.assertEqual(resolution["widescreen"], "auto")
            self.assertEqual(rendering["texture_scale"], texture)
            self.assertEqual(rendering["aa"], "off")
            self.assertEqual(config["audio"], {"output": {"character": "clear"}})

    def test_bad_source_writes_nothing(self):
        with tempfile.TemporaryDirectory() as folder:
            disc = Path(folder) / "disc"
            output = Path(folder) / "out"
            (disc / FIRST).parent.mkdir(parents=True)
            (disc / FIRST).write_bytes(bytes(329728))
            with self.assertRaisesRegex(ValueError, "unmodified"):
                generate(disc, output, False)
            self.assertFalse(output.exists())

    @unittest.skipUnless(os.getenv("BOF3_TREE"), "requires extracted US disc")
    def test_local_generation(self):
        disc = Path(os.environ["BOF3_TREE"])
        original = (disc / FIRST).read_bytes()
        page = original[FONT_OFFSET : FONT_OFFSET + PAGE_SIZE]
        with tempfile.TemporaryDirectory() as folder:
            output = Path(folder) / "private"
            generate(disc, output, False)
            with self.assertRaises(FileExistsError):
                generate(disc, output, True)
            with zipfile.ZipFile(output / "mods/remaster.pk4") as pack:
                self.assertEqual(pack.namelist(), ["mod.toml", "profile.toml"])
            with zipfile.ZipFile(output / "private-font.pk4") as pack:
                manifest = tomllib.loads(pack.read("assets/entries.toml").decode())
                (entry,) = manifest["entries"]
                self.assertEqual(entry["sha256"], hashlib.sha256(page).hexdigest())
                self.assertEqual(pack.read(entry["file"]), sharpen_font(page))
                self.assertNotEqual(pack.read(entry["file"]), page)
        self.assertEqual((disc / FIRST).read_bytes(), original)


if __name__ == "__main__":
    unittest.main()
