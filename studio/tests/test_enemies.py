import struct
import unittest

import numpy as np

from studio.actors.enemies import (
    animation,
    battle_entries,
    bounds,
    draw,
    enemy_record,
    lookup,
    myria,
    render,
)


class EnemyTests(unittest.TestCase):
    # A two-step clip reusing a mirrored pose across the UV page boundary.
    record = struct.pack(
        "<BBBBBBBBHBBbbBB", 1, 3, 3, 0, 2, 0, 128, 1, 2, 1, 128, -1, -2, 255, 255
    )

    def test_raw_enemy_comparison_ignores_neighbors_but_requires_every_byte(self):
        block = bytes(0x48) + bytes([1]) * 0x88 + bytes([2]) * 0x88
        self.assertEqual(enemy_record(block, 1), bytes([2]) * 0x88)
        self.assertNotEqual(enemy_record(block, 0), enemy_record(block, 1))
        with self.assertRaises(ValueError):
            enemy_record(block[:-1], 1)
        with self.assertRaises(ValueError):
            enemy_record(block, -1)

    def test_animation_timing_and_invalid_loop(self):
        frames, steps, loop = animation(self.record, [(2, 2)])
        self.assertEqual(steps, [(0, 100), (0, 67)])
        self.assertEqual(loop, 1)
        self.assertEqual(bounds([(frames, steps, loop)]), (-1, -2, 2, 2))
        with self.assertRaisesRegex(ValueError, "jump"):
            animation(self.record[:7] + bytes([2]) + self.record[8:], [(2, 2)])

    def test_scripted_entry_needs_scene_and_spawn_shape(self):
        entry = bytes.fromhex("70002f01010509001204020058ffff0101")
        actors = [{"id": 47}]
        self.assertEqual(battle_entries(entry, actors), {1: [(47, 0)]})
        self.assertFalse(battle_entries(entry, [{"id": 48}]))
        self.assertFalse(battle_entries(entry[:9] + bytes(8), actors))

    def test_render_uses_nontransparent_texels_in_order(self):
        page = np.zeros((256, 1024), dtype=np.uint8)
        page[255, 255], page[255, 0], page[0, 255] = 1, 2, 3
        palette = np.zeros(512, dtype=np.uint16)
        palette[:4] = [0, 31, 0x8000, 0x7FFF]
        actor = {
            "texture_mode": 1,
            "texture_page": 7,
            "texture_v": 0,
            "clut_select": 16,
        }
        atlas = lookup(page, palette, actor)
        sheet = {"records": [self.record.hex()], "slots": [0, 0]}
        _, rect, rows, tags, _ = render(sheet, atlas, [(2, 2)])
        self.assertEqual(tags[0]["loopFrom"], 1)
        self.assertEqual(tags[0]["slots"], [0, 1])
        self.assertEqual(rows[0][0].getpixel((0, 0)), (0, 0, 0, 128))
        self.assertEqual(rows[0][0].getpixel((1, 0)), (255, 0, 0, 255))
        self.assertEqual(rows[0][0].getpixel((1, 1)), (255, 255, 255, 255))
        overlay = draw(
            [(-1, -2, 255, 255, 1, 1, False), (-1, -2, 0, 0, 1, 1, False)], atlas, rect
        )
        self.assertEqual(overlay.getpixel((0, 0)), (255, 0, 0, 255))

    def test_clut_selector_spacing_is_not_an_index_mask(self):
        page = np.zeros((256, 1024), dtype=np.uint8)
        palette = np.full(512, 31, dtype=np.uint16)
        actor = {
            "texture_mode": 2,
            "texture_page": 7,
            "texture_v": 0,
            "clut_select": 134,
        }
        _, colors = lookup(page, palette, actor)
        self.assertEqual(colors[63].tolist(), [255, 0, 0, 255])
        self.assertEqual(colors[64].tolist(), [0, 0, 0, 0])

    def test_myria_layers_share_clock_and_keep_raw_motions(self):
        sections = [{"records": [self.record.hex()], "slots": [0, 0]}] * 3
        actors = [
            {
                "id": scene,
                "texture_mode": 1,
                "texture_page": 7 + i * 2,
                "texture_v": 0,
                "clut_select": 16,
                "script_section": i,
            }
            for i, scene in enumerate((781, 780, 792))
        ]
        page = np.repeat(np.arange(1, 5, dtype=np.uint8), 256)[None, :].repeat(256, 0)
        palette = np.zeros(256, dtype=np.uint16)
        palette[1:4] = [31, 31 << 5, 31 << 10]
        _, rect, rows, tags, _ = myria(sections, actors, page, palette, [(2, 2)])
        self.assertEqual(rect, (-61, -75, 62, 116))
        self.assertEqual(len(tags), 4)
        self.assertEqual(tags[0]["to"], 1)
        self.assertEqual(rows[0][0].getpixel((13, 114)), (255, 0, 0, 255))
        self.assertEqual(rows[0][0].getpixel((0, 0)), (0, 255, 0, 255))
        self.assertEqual(rows[0][0].getpixel((60, 73)), (0, 255, 0, 255))
        self.assertEqual(rows[-1][0].getpixel((60, 73)), (0, 0, 255, 255))
