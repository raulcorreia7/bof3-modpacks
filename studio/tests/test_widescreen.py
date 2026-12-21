"""Frame matching, padding, and menu panel clipping regressions."""

import json
import tempfile
import unittest
from pathlib import Path

from PIL import Image

from studio.rendering.widescreen import check_menu, pair, rows


class WideTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.folder = self.root / "widescreen"
        for mode, width in (("off", 640), ("21_9", 1120)):
            (self.folder / mode).mkdir(parents=True)
            Image.new("RGB", (width, 480), "orange").save(
                self.folder / mode / "shot-2700.png"
            )

    def test_padding_and_scene_links(self):
        record = pair(self.folder, self.folder, "menu", 2700)
        (self.folder / "index.json").write_text(json.dumps({"records": [record]}))
        (row,) = rows(self.root, self.root)
        self.assertEqual(
            row[:7], ["ultrawide", "", 2700, "Party menu", 42.8571, 255, False]
        )
        self.assertEqual(
            row[-2:], ["scenes/wide-menu/a-2700.png", "scenes/wide-menu/b-2700.png"]
        )
        with Image.open(self.root / row[-2]) as left:
            self.assertEqual(left.size, (1120, 480))
            self.assertEqual(left.getbbox(), (240, 0, 880, 480))

    def test_divergent_center_is_rejected(self):
        Image.new("RGB", (640, 480), "red").save(self.folder / "off/shot-2700.png")
        with self.assertRaisesRegex(ValueError, "center mismatch"):
            pair(self.folder, self.folder, "menu", 2700)

    def test_parked_panels_must_be_hidden(self):
        wide = Image.new("RGB", (1120, 480), "brown")
        wide.save(self.folder / "b-2700.png")
        wide.putpixel((240, 32), (0, 0, 0))
        wide.save(self.folder / "b-3050.png")
        check_menu(self.folder)
        for x in (239, 880):
            wide.putpixel((x, 32), (0, 0, 0))
            wide.save(self.folder / "b-3050.png")
            with self.assertRaisesRegex(ValueError, "leaked"):
                check_menu(self.folder)
            wide.putpixel((x, 32), wide.getpixel((0, 0)))
