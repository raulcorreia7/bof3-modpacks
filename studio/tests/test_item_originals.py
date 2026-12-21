"""Reproduce the inventory row contract without embedding original game art."""

import tempfile
import unittest
from pathlib import Path

import numpy as np
from PIL import Image

from ..artwork.item_originals import originals, sprite_ids
from ..artwork.items import SHEETS


def game_image():
    image = bytearray(0x37860)
    image[0x37850:] = bytes.fromhex("06 08 0a 09 0b 0c 06 06 06 06 14 15 16 00 00 00")
    # Keep the high nibble set so a missing Item_GetIcon mask is visible.
    for slot in range(1, 83):
        image[0x338DC + 24 * slot + 14] = 0xF1
    for slot in range(1, 68):
        image[0x340A4 + 22 * slot + 14] = (2, 3, 4)[slot % 3]
    for slot in range(1, 52):
        image[0x3467C + 20 * slot + 14] = (5, 10, 11)[slot % 3]
    return image


class ItemOriginals(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.output = self.root / "output"
        catalog = self.root / "work/t1-extracted/catalog"
        # Pack 4-bit pixels into the two uploads per 32-line strip used by FIRST.
        page = np.zeros((256, 256), dtype=np.uint8)
        colors = np.zeros((16, 16), dtype="<u2")
        for index, sprite in enumerate((6, 8, 9, 10, 11, 12, 20, 21), 1):
            page[248, 56 + sprite * 8] = index
            colors[12, index] = 0x8000 | index
        strips = page.reshape(8, 32, 2, 128).transpose(0, 2, 1, 3).flatten()
        raw = strips[::2] | (strips[1::2] << 4)
        for file, data in [
            ("code/BIN/ETC/GAME/0.emi0", game_image()),
            ("texture/BIN/ETC/FIRST/3.img", raw.tobytes()),
            ("palette/BIN/ETC/FIRST/8.clut", colors.tobytes()),
        ]:
            path = catalog / file
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)

    def test_native_cells_and_complete_slot_set(self):
        result = originals(self.root, self.output)
        self.assertEqual(
            set(result), {f"{cat}/{slot}" for cat, _, ids in SHEETS for slot in ids}
        )
        for slot, index in [
            ("0/1", 1),
            ("4/15", 1),
            ("1/82", 2),
            ("2/1", 3),
            ("2/2", 5),
            ("2/3", 4),
            ("3/1", 7),
            ("3/2", 8),
            ("3/3", 6),
        ]:
            self.assertEqual(result[slot], f"original/{slot}.png")
            with Image.open(self.output / result[slot]) as image:
                self.assertEqual(image.size, (8, 8))
                self.assertEqual(image.mode, "RGBA")
                self.assertEqual(
                    image.getpixel((0, 0)), (index * 8 + (index >> 2), 0, 0, 255)
                )
                self.assertEqual(image.getbbox(), (0, 0, 1, 1))

    def test_bad_table_or_type_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "USA GAME"):
            sprite_ids(b"")
        image = game_image()
        image[0x3467C + 20 + 14] = 7
        with self.assertRaisesRegex(ValueError, "3/1"):
            sprite_ids(image)

    def test_dump_validation_precedes_export(self):
        with self.assertRaisesRegex(ValueError, "Missing observed capture"):
            originals(self.root, self.output, dumps=[self.root])
        self.assertFalse(self.output.exists())
