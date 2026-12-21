"""Check the inventory's direct category and item routing, including edited cells."""

import json
import shutil
import tomllib
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch
from zipfile import ZipFile

from PIL import Image

from ..artwork.items import (
    TABLES,
    build,
    cutout,
    override_image,
    overrides,
    sheet_cells,
    write_gallery,
)
from ..paths import STUDIO_DIR
from ..rendering import effects


class ItemArt(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.edits = self.root / "edits"
        (self.edits / "0").mkdir(parents=True)

    def test_prepare_cutouts_preserves_studio_gallery(self):
        for file in ("index.html", "items.js", "items.css"):
            (self.root / file).write_text("Studio")
        Image.new("RGBA", (32, 32), "white").save(self.root / "source.png")
        write_gallery(self.root, [{"path": "source.png", "category": 0, "id": 1}])
        self.assertEqual((self.root / "index.html").read_text(), "Studio")
        self.assertTrue((self.root / "preview/0/1.png").is_file())

    def test_publish_faithful_sheet_alongside_illustration_source(self):
        site = self.root / "studio"
        icons = site / "items"
        art = self.root / "icon-fidelity"
        (self.root / "spells").mkdir()
        (self.root / "spells/index.json").write_text('{"effects":[]}')
        (icons / "source").mkdir(parents=True)
        (icons / "source/supplies.svg").write_text("Illustrated")
        (icons / "index.json").write_text(
            '[{"category":0,"id":1,"source":"source/supplies.svg"}]'
        )
        (art / "items/0").mkdir(parents=True)
        (art / "faithful-items.pk4").touch()
        Image.new("RGBA", (32, 32), "white").save(art / "items/0/1.png")
        with patch.object(
            effects, "originals", return_value={"0/1": "original/0/1.png"}
        ):
            effects.publish(site, self.root)
        master = (STUDIO_DIR / "art") / "items-fidelity.svg"
        self.assertEqual(
            (icons / "source/items-fidelity.svg").read_bytes(), master.read_bytes()
        )
        self.assertEqual((icons / "source/supplies.svg").read_text(), "Illustrated")
        [row] = json.loads((icons / "index.json").read_text())
        self.assertEqual(row["faithful"], "faithful/0/1.png")
        self.assertEqual(row["source"], "source/supplies.svg")

    def test_strict_member_names(self):
        with self.assertRaisesRegex(ValueError, "No PNG"):
            overrides(self.edits)
        for name in ("0.png", "01.png", "92.png", "1.PNG"):
            with self.subTest(name=name):
                path = self.edits / "0" / name
                path.touch()
                with self.assertRaisesRegex(ValueError, "Unknown"):
                    overrides(self.edits)
                path.unlink()

    def test_exact_png_format(self):
        path = self.edits / "0" / "1.png"
        for mode, size in (("RGB", 32), ("RGBA", 16)):
            Image.new(mode, (size, size)).save(path)
            with self.assertRaisesRegex(ValueError, "RGBA"):
                override_image(path)

    def test_alpha_test_does_not_change_master(self):
        icon = Image.new("RGBA", (2, 1))
        icon.putalpha(Image.frombytes("L", (2, 1), bytes((127, 128))))
        self.assertEqual(cutout(icon).getchannel("A").tobytes(), bytes((0, 255)))
        self.assertEqual(icon.getchannel("A").tobytes(), bytes((127, 128)))

    def test_reject_out_of_order_svg(self):
        svg = self.root / "wrong.svg"
        svg.write_text('<svg><g id="item-2"/><g id="item-1"/></svg>')
        with self.assertRaisesRegex(ValueError, "order"):
            list(sheet_cells(svg, (1, 2)))

    @unittest.skipUnless(shutil.which("rsvg-convert"), "needs librsvg")
    def test_pack_and_gallery(self):
        out = self.root / "result"
        edited = Image.new("RGBA", (32, 32))
        edited.putpixel((7, 8), (31, 60, 90, 128))
        edited.save(self.edits / "0" / "1.png")
        for table in TABLES:
            (self.root / f"{table}.json").write_text(
                '[{"name":"Unused"},{"name":"A<B"}]'
            )
        pack = build(out, self.edits, self.root)
        expected = {
            f"media/items/{cat}/{i}.png"
            for cat, count in enumerate((91, 82, 67, 51, 15))
            for i in range(1, count + 1)
        }
        rows = json.loads((out / "index.json").read_text())
        self.assertEqual(
            [r["path"] for r in rows if r["edited"]], ["media/items/0/1.png"]
        )
        page = (out / "index.html").read_text()
        self.assertIn("A&lt;B", page)
        self.assertIn("Experimental illustrations", page)
        self.assertIn('href="illustrated-items.pk4"', page)
        self.assertNotIn('href="faithful-items.pk4"', page)
        self.assertEqual({row["path"] for row in rows}, expected)
        armor = next(r for r in rows if r["path"] == "media/items/2/67.png")
        self.assertEqual((armor["source"], armor["cell"]), ("source/armor.svg", 32))
        with ZipFile(pack) as archive:
            self.assertEqual(archive.namelist(), sorted(expected | {"mod.toml"}))
            self.assertIsNone(archive.testzip())
            mod = tomllib.loads(archive.read("mod.toml").decode())
            self.assertEqual(
                (mod["id"], mod["api_version"], mod["textures"]),
                ("illustrated-items", 1, True),
            )
            for key in expected:
                self.assertEqual(archive.read(key), (out / key).read_bytes())
                with Image.open(out / key) as icon:
                    self.assertEqual((icon.mode, icon.size), ("RGBA", (32, 32)))
                    self.assertIsNotNone(cutout(icon).getbbox(), key)
        with Image.open(out / "media/items/0/1.png") as icon:
            self.assertEqual(icon.tobytes(), edited.tobytes())
        with Image.open(out / "preview/0/1.png") as icon:
            self.assertEqual(icon.tobytes(), cutout(edited).tobytes())
