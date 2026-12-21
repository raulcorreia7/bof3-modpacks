"""Verify direct replay boundaries without running the native survey."""

import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

from ..rendering import casts
from ..rendering import spell_timing as timing


class TimingTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.work = Path(tmp.name)
        self.cast = {
            "id": 36,
            "name": "Recall",
            "archive": "MAGIC094.EMI",
            "loaded": 100,
            "proof": "caster=0 selector=0 ability=94",
            "selection": 9,
            "resolvedId": 94,
            "resolvedSelection": 8,
        }
        self.trace = self.work / "actions.txt"
        self.trace.write_text(
            "98 3 2 0 0 0 1 0 4 36 1\n"
            "100 3 2 0 0 0 1 0 4 94 1 11:2:8\n"
            "102 3 2 0 0 0 1 0 4 94 1 12:1:59\n"
            "104 3 2 1 0 0 1 0 4 94 0\n"
            "132 3 0 0 0 0 1 0 4 94 0\n"
            "134 3 0 1 0 0 2 3 0 0 0\n"
        )
        self.frames = timing.parse_trace(self.trace)

    def test_child_after_resolved_callback_and_next_physical_action(self):
        events = [
            {"image": "emi/bmagic/magic094/03", "vblank": 100},
            {"image": "emi/bmagic/magic120/03", "vblank": 274},
        ]
        row = timing.timing(self.cast, self.frames, events)
        self.assertEqual(row["id"], 36)
        self.assertEqual(row["callback"], 0)
        self.assertEqual(row["magic"], 2)
        self.assertEqual(row["lastEffect"], 2)
        self.assertEqual(row["finished"], 4)
        self.assertEqual(row["leaveTurn"], 32)
        self.assertEqual(row["nextAction"], 34)
        self.assertEqual(row["nextActionCaster"], 3)
        self.assertEqual(row["nextMagic"], 174)

    def test_observation_limit_is_not_a_finish(self):
        result = timing.timing(self.cast, self.frames[:3], [])
        self.assertIsNone(result["finished"])
        self.assertIsNone(result["nextAction"])
        self.assertEqual(result["observedThrough"], 2)

    def test_mismatched_caster_turn_and_selection_fail(self):
        for update in ({"proof": "caster=1"}, {"resolvedSelection": 9}):
            with self.assertRaises(ValueError):
                timing.timing(self.cast | update, self.frames, [])
        self.frames[2] = self.frames[2]._replace(cursor=2)
        with self.assertRaisesRegex(ValueError, "changed"):
            timing.timing(self.cast, self.frames, [])

    def test_duplicate_tick_fails(self):
        self.trace.write_text(self.trace.read_text() * 2)
        with self.assertRaisesRegex(ValueError, "Non-monotonic"):
            timing.parse_trace(self.trace)

    def test_first_draw_from_later_turn_excluded_before_vram_lookup(self):
        path = self.work / "observed.bin"
        path.write_bytes(bytes(65536) + (134).to_bytes(2, "little"))
        row = timing.timing(self.cast, self.frames, [])
        self.assertIsNone(timing.last_draw(path, None, [1], row))

    def test_confirmation_only_appended_to_direct_result_panels(self):
        original = "wait vblanks 600\n"
        route = self.work / "route.txt"
        route.write_text(original)
        for ability, direct, tap in [(58, False, False), (59, True, False)] + [
            (i, True, True) for i in (58, 60, 65, 68, 216)
        ]:
            folder = self.work / f"{ability}-{direct}"
            folder.mkdir()
            args = SimpleNamespace(work=self.work, direct=direct)
            steps, _, _ = casts.setup_battle(args, ability, folder)
            expected = original + ("\nhold cross for 4\n" if tap else "")
            self.assertEqual(steps.read_text(), expected)
            self.assertEqual(route.read_text(), original)

    def test_weretiger_direct_card_has_matching_sprite_section(self):
        seed = bytearray(0x20000)
        seed[0x2000:0x2002] = b"SC"
        seed[0x2200] = seed[0x2270] = 1
        source = self.work / "field-seed"
        source.mkdir()
        (source / "card1.mcr").write_bytes(seed)
        folder = self.work / "run"
        folder.mkdir()
        args = SimpleNamespace(work=self.work, direct=True)
        route = self.work / "fields.txt"
        route.write_text(
            "wait image emi/world02/area090/13 timeout 900\nwait vblanks 90\n"
        )
        with patch.object(casts, "ensure_route", return_value=route):
            steps, _, end = casts.setup_battle(args, 64, folder)
        self.assertNotIn("area090", steps.read_text())
        self.assertEqual((source / "card1.mcr").read_bytes(), seed)
        data = bytearray((folder / "saves/card1.mcr").read_bytes())
        self.assertEqual(data[0x2224], 29)
        self.assertEqual(data[0x2882:0x2888], bytes((4, 255, 255)) * 2)
        self.assertEqual(data[0x294C], 0x8D)
        checksum = int.from_bytes(data[0x2270:0x2272], "little")
        data[0x2270:0x2272] = bytes(2)
        self.assertEqual(sum(data[0x2200:0x32B0]) & 65535, checksum)
        self.assertLess(4400, end)
        self.assertEqual(casts.sample_ticks(64, direct=True), (4400,))
        self.assertEqual(casts.sample_ticks(64), (3880,))

    def test_weretiger_requires_matching_party_and_scene(self):
        images = [
            {"image": "emi/plchar/plp457/00", "vblank": 2346},
            {"image": "emi/world00/area029/13", "vblank": 2466},
            {"image": "emi/bmagic/magic064/03", "vblank": 3860},
        ]
        report = {"reason": "frames reached", "images": images}
        archive = "BIN/BMAGIC/MAGIC064.EMI"
        self.assertEqual(casts.archive_tick(report, archive, field=True), 3860)
        images.pop(0)
        self.assertIsNone(casts.archive_tick(report, archive, field=True))
