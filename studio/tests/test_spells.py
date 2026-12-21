import hashlib
import json
import struct
import tempfile
import unittest
from pathlib import Path

import numpy as np
from PIL import Image

from studio.rendering import spell_survey
from studio.rendering.spells import (
    ACTION_TABLE,
    NO_ARCHIVE,
    Entry,
    dispatch,
    entries,
    pixels,
    sampled_pixels,
    sampled_views,
    texture,
)


class SpellTests(unittest.TestCase):
    def test_action_table_can_redirect_and_share_an_archive(self):
        blob = bytearray(232 + 151 * 8)
        blob[:4] = bytes([0, 1, 42, 3])
        for sel, slot in ((0, NO_ARCHIVE), (1, 293), (42, 299), (3, 299)):
            struct.pack_into("<H", blob, 232 + 8 * sel, slot)
        overlay = Entry(15, 0, ACTION_TABLE, blob)
        groups = dispatch(overlay, [{"name": str(i)} for i in range(228)])
        self.assertEqual(groups[293], [{"id": 1, "name": "1", "selection": 1}])
        self.assertEqual([x["id"] for x in groups[299]], [2, 3])
        self.assertEqual(len(groups[NO_ARCHIVE]), 225)
        blob[4] = 151
        with self.assertRaises(ValueError):
            dispatch(overlay, [{"name": ""}] * 228)

    def test_sector_order_palette_alpha_and_content_sharing(self):
        data = bytes([0x21]) * 2048 + bytes(2048)
        upload = Entry(4, 3, 0x1A080200, data)
        palette = Entry(
            5, 0, 0x80036C00, struct.pack("<HHH", 0, 31, 0x83E0) + bytes(506)
        )
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp)
            row = texture(upload, palette, out)
            self.assertEqual(row["position"], [832, 256])
            self.assertEqual(
                row["path"], texture(upload._replace(slot=9), palette, out)["path"]
            )
            with Image.open(out / row["path"]) as im:
                self.assertEqual(im.size, (256, 32))
                self.assertEqual(im.getpixel((0, 0)), (255, 0, 0, 255))
                self.assertEqual(im.getpixel((1, 0)), (0, 255, 0, 128))
                self.assertEqual(im.getpixel((128, 0)), (0, 0, 0, 0))
        data = b"".join(bytes([i]) * 2048 for i in range(8))
        sheet = pixels(Entry(4, 3, 0x1A080400, data))
        self.assertEqual(sheet.shape, (64, 256))
        self.assertEqual(sheet[32, 192], 7)

    def test_truncated_entries_fail(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "MAGIC001.EMI"
            header = bytearray(2048)
            header[0] = 1
            header[8:16] = b"MATH_TBL"
            header[16] = 32
            path.write_bytes(header)
            with self.assertRaisesRegex(ValueError, "Truncated"):
                list(entries(path))

    def test_draw_preview_keeps_source_coordinates_and_runtime_alpha(self):
        indices = np.array([[0, 1, 2, 3], [3, 0, 2, 1]], dtype=np.uint8)
        colors = np.array([0x8000, 0x001F, 0, 0xFC00], dtype=np.uint16)
        sample = {
            "regions": [[0, 0, 3, 1], [1, 1, 3, 1]],
            "blend": ["opaque"],
            "clear": [0],
            "black": [2],
        }
        rgba = sampled_pixels(indices, colors, sample)
        self.assertEqual(rgba.shape, (2, 4, 4))
        self.assertEqual(rgba[0, 0].tolist(), [0, 0, 0, 0])
        self.assertEqual(rgba[0, 1].tolist(), [255, 0, 0, 255])
        self.assertEqual(rgba[0, 2].tolist(), [0, 0, 0, 255])
        self.assertFalse(rgba[0, 3].any())
        self.assertFalse(rgba[1, 0].any())
        self.assertEqual(colors.tolist(), [0x8000, 31, 0, 0xFC00])
        sample["blend"] = ["add"]
        self.assertFalse(sampled_pixels(indices, colors, sample)[0, 2].any())
        with self.assertRaisesRegex(ValueError, "transparency"):
            sampled_pixels(indices, colors, {**sample, "clear": [3]})
        for rect in ([-1, 0, 1, 1], [0, 1, 5, 1], [0, 0, 3, 0], [1, 1, 3, 2]):
            with self.assertRaisesRegex(ValueError, "rectangle"):
                sampled_pixels(indices, colors, {**sample, "regions": [rect]})

    def test_observed_palette_requires_matching_archive_and_keeps_raw(self):
        header = bytearray(2048)
        header[0] = 2
        header[8:16] = b"MATH_TBL"
        struct.pack_into("<II4xH", header, 16, 4096, 0x1A080200, 3)
        struct.pack_into("<II4xH", header, 32, 512, 0x80036C00, 0)
        palette = bytearray(512)
        struct.pack_into("<H", palette, 17 * 2, 0x83E0)
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp)
            path = out / "MAGIC001.EMI"
            path.write_bytes(header + bytes([0x11]) * 4096 + palette)
            upload, bank = entries(path)
            row = texture(upload, bank, out)
            art = {"textures": [row]}
            sample = {
                "slot": 0,
                "clut": [16, 506],
                "ticks": [10, 14],
                "draws": 2,
                "blend": ["opaque"],
                "regions": [[126, 0, 4, 2]],
            }
            evidence = {"cast": 1, "sha256": "stale", "samples": [sample]}
            sampled_views(path, art, evidence, out)
            self.assertNotIn("audit", art)
            evidence["sha256"] = hashlib.sha256(path.read_bytes()).hexdigest()
            sampled_views(path, art, evidence, out)
            self.assertEqual(art["audit"], {"cast": 1, "samples": 1})
            self.assertEqual(len(row["views"]), 3)
            preview = row["views"][-1]
            self.assertEqual(row["preview"], preview["path"])
            self.assertEqual(preview["source"], row["views"][1]["path"])
            with Image.open(out / preview["path"]) as im:
                self.assertEqual(im.getpixel((125, 0)), (0, 0, 0, 0))
                self.assertEqual(im.getpixel((126, 0)), (0, 255, 0, 255))
                self.assertEqual(im.getpixel((129, 1)), (0, 255, 0, 255))
                self.assertEqual(im.getpixel((130, 1)), (0, 0, 0, 0))
            with Image.open(out / preview["source"]) as im:
                self.assertEqual(im.getpixel((125, 0)), (0, 255, 0, 128))
            for change in ({"slot": 42}, {"clut": [64, 506]}):
                with self.assertRaisesRegex(ValueError, "MAGIC001.EMI"):
                    sampled_views(
                        path, art, {**evidence, "samples": [{**sample, **change}]}, out
                    )

    def test_survey_coordinates_and_draw_bounds(self):
        path = Path(__file__).parents[1] / "spell_regions.json"
        records = json.loads(path.read_text())
        self.assertEqual(len(records), 76)
        for key, evidence in records.items():
            self.assertEqual(key, f"MAGIC{evidence['cast']:03}.EMI")
            self.assertRegex(evidence["sha256"], r"^[0-9a-f]{64}$")
            for sample in evidence["samples"]:
                self.assertGreater(sample["draws"], 0)
                self.assertLessEqual(*sample["ticks"])
                self.assertLess(sample["ticks"][1], evidence["through"])
                self.assertTrue(sample["regions"])
                self.assertIn(sample["clut"][0], range(0, 256, 16))
                self.assertIn(sample["clut"][1], (482, 506))
                for x, y, w, h in sample["regions"]:
                    self.assertTrue(0 <= x < x + w <= 256 and 0 <= y < y + h <= 256)
        inferno = records["MAGIC093.EMI"]["samples"][0]
        self.assertEqual(inferno["regions"], [[64, 48, 129, 208]])
        whelp = records["MAGIC120.EMI"]["samples"]
        self.assertEqual({s["clut"][0] for s in whelp}, {0, 16, 32})
        temptation = records["MAGIC225.EMI"]["samples"]
        self.assertEqual({s["slot"] for s in temptation}, {4, 6})
        self.assertEqual(
            records["MAGIC067.EMI"]["samples"][1]["regions"], [[128, 0, 48, 8]]
        )
        self.assertFalse(records["MAGIC006.EMI"]["samples"])


class SpellSurveyTests(unittest.TestCase):
    def test_mask_retains_holes_and_crop_order_for_wrapped_uvs(self):
        rows = np.array(
            [
                [10, 29 | 1024, 0, 0, 0, 0, 0, 3, 2],
                [10, 29 | 1024 | 2048, 0, 0, 0, 4, 0, 6, 2],
                [10, 29, 0, 0, 0, 254, 4, 257, 5],
            ]
        )
        mask = spell_survey.draw_mask(rows, 4)
        self.assertEqual(
            spell_survey.rectangles(mask),
            [
                [0, 0, 3, 2],
                [5, 0, 2, 2],
                [0, 4, 2, 2],
                [254, 4, 2, 2],
            ],
        )

    def test_first_upload_ownership_and_measured_palette(self):
        first = Entry(0, 3, 0x1A080400, bytes([2]) * 8192)
        overlay = Entry(1, 3, 0x1C080200, bytes([0x21]) * 4096)
        palette = Entry(
            2, 0, 0x80036C00, struct.pack("<HHH", 0, 31, 0x8000) + bytes(506)
        )
        slots = [first, overlay, palette]
        page, owner = spell_survey.page_layout(slots)
        self.assertEqual(page[0, :65].tolist(), [0x202] * 64 + [0x2121])
        self.assertEqual(owner[0, :65].tolist(), [1] * 64 + [2])
        texture_info = {
            "depth": 4,
            "slot": 1,
            "palette_slot": 2,
            "position": [896, 256],
        }
        row = np.zeros(265, dtype="<u2")
        row[:9] = [400, 30, 506 * 64, 0, 0, 0, 0, 3, 7]
        row[10] = 31
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "draw.bin"

            def read():
                path.write_bytes(page.tobytes() + row.tobytes())
                return spell_survey.survey(path, slots, [texture_info], 401)

            self.assertEqual(
                read(),
                [
                    {
                        "slot": 1,
                        "clut": [0, 506],
                        "ticks": [400, 400],
                        "draws": 1,
                        "blend": ["opaque"],
                        "regions": [[0, 0, 4, 8]],
                        "clear": [2],
                    }
                ],
            )
            self.assertEqual(spell_survey.survey(path, slots, [texture_info], 400), [])
            row[2] = 507 * 64
            self.assertEqual(read(), [])
            row[2] = 506 * 64
            row[10] = 0x1234
            with self.assertRaisesRegex(ValueError, "runtime palette"):
                read()
            page[1, 64] = 0
            with self.assertRaisesRegex(ValueError, "sector order"):
                read()

    def test_clip_window_ends_before_next_spell(self):
        cast = {"id": 93, "loaded": 7233, "tick": 7426}
        events = [
            {"vblank": 7233, "image": "emi/bmagic/magic093/03"},
            {"vblank": 7598, "image": "emi/bmagic/magic120/03"},
        ]
        self.assertEqual(spell_survey.through_tick(cast, events), 7598)
        self.assertEqual(spell_survey.through_tick(cast, []), 7714)
        self.assertEqual(
            spell_survey.through_tick({"id": 67, "loaded": 7169, "tick": 7482}, []),
            7682,
        )
