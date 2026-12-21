"""Validate the Dauna fixture, callback grouping and candidate frame selection."""

import tempfile
import unittest
import zipfile
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

import numpy as np
from PIL import Image

from ..rendering import casts


class CastTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)

    def test_group_by_archive_and_callback(self):
        data = [
            {
                "archive": "a",
                "abilities": [
                    {"id": 11, "selection": 68},
                    {"id": 18, "selection": 5},
                    {"id": 141, "selection": 68},
                ],
            },
            {"archive": "b", "abilities": [{"id": 91, "selection": 5}]},
        ]
        self.assertEqual(
            [g["ids"] for g in casts.selections(data)], [[11, 141], [18], [91]]
        )
        data[0]["abilities"][0]["id"] = 228
        with self.assertRaises(ValueError):
            list(casts.selections(data))

    def test_direct_separates_shared_ids_without_relabeling(self):
        actions = [
            {"id": 32, "name": "Absorb", "selection": 44},
            {"id": 70, "name": "Heal", "selection": 44},
            {"id": 174, "name": "Heal", "selection": 44},
        ]
        data = [{"archive": "MAGIC070", "abilities": actions}]
        self.assertEqual(len(list(casts.selections(data))), 1)
        direct = list(casts.selections(data, direct=True))
        self.assertEqual([g["ids"] for g in direct], [[70], [32], [174]])
        for group in direct:
            self.assertEqual(group["sharedIds"], [32, 70, 174])
            self.assertEqual([a["id"] for a in group["abilities"]], group["ids"])

    def test_direct_requires_exact_first_player_action(self):
        intended = "caster=0 selector=64 ability=129"
        hit = "caster=0 target=3 ability=129"
        noise = "pack=other caster=0 selector=64 ability=2\npack=cast caster=4 target=0 ability=3\n"
        log = noise + f"INFO mods pack=cast {intended}\nINFO mods pack=cast {hit}"
        self.assertEqual(casts.action_proof(log, 129), intended)
        self.assertEqual(casts.action_proof("pack=cast " + hit, 129), hit)
        self.assertIsNone(casts.action_proof(log, 12))
        self.assertIsNone(casts.action_proof(noise, 2))
        self.assertIsNone(
            casts.action_proof("pack=cast caster=0 target=1 ability=70\n" + log, 129)
        )

    def test_field_only_row_never_renders_a_battle_menu_as_a_cast(self):
        args = SimpleNamespace(ids=[80], direct=True, work=self.root)
        with patch.object(casts, "replay") as run:
            self.assertIsNone(casts.capture(args, {"abilities": [{"id": 80}]}))
            run.assert_not_called()

    def test_grouped_and_direct_caches_are_incompatible(self):
        args = SimpleNamespace(
            binary=self.root / "enhanced", work=self.root, disc=self.root / "game.cue"
        )
        for path in (args.binary, self.root / "game.so", args.disc):
            path.write_bytes(b"fixture")
        casts.validate_fixture(args, "route")
        args.direct = True
        with self.assertRaisesRegex(ValueError, "fresh"):
            casts.validate_fixture(args, "route")

    def test_random_cast_requires_both_observed_ids_and_a_legal_result(self):
        for command, outcome in ((36, 94), (37, 102), (140, 102)):
            proof = f"caster=0 selector=3 ability={command} resolved={outcome}"
            log = f"INFO mods pack=cast {proof}\nINFO mods pack=cast caster=0 target=3 ability={outcome}"
            self.assertEqual(casts.action_proof(log, command), proof)
            self.assertIsNone(casts.action_proof(log, outcome))
            (self.root / "log.txt").write_text(log)
            result = {"proof": proof, "resolvedId": outcome}
            self.assertTrue(casts.verified_event(self.root, command, result))
            (self.root / "log.txt").write_text(
                "ERROR input route failed at line 3\n" + log
            )
            self.assertFalse(casts.verified_event(self.root, command, result))
            self.assertFalse(casts.verified_event(self.root, 0, {}))
            self.assertFalse(
                casts.verified_event(self.root, command, result, direct=False)
            )
            (self.root / "log.txt").write_text(log)
            self.assertFalse(
                casts.verified_event(self.root, command, dict(result, reason="failed"))
            )
            result["resolvedId"] = 70
            self.assertFalse(casts.verified_event(self.root, command, result))
        for ability, suffix in ((36, " resolved=102"), (37, ""), (94, " resolved=91")):
            log = f"pack=cast caster=0 selector=3 ability={ability}{suffix}"
            self.assertIsNone(casts.action_proof(log, ability))

    def test_direct_camp_seed_is_private_and_rejects_mixed_inputs(self):
        args = SimpleNamespace(
            validation=self.root, work=self.root / "work", ids=[76], index_only=False
        )
        source = self.root / "field4x/seed/saves"
        source.mkdir(parents=True)
        args.work.mkdir()
        (source / "card1.mcr").write_bytes(b"camp")
        (source / "card2.mcr").write_bytes(b"second card")
        casts.direct_seed(args)
        (source / "card1.mcr").write_bytes(b"changed")
        self.assertEqual((args.work / "field-seed/card1.mcr").read_bytes(), b"camp")
        with self.assertRaisesRegex(ValueError, "fresh"):
            casts.direct_seed(args)

    def test_direct_marker_used_by_compatible_motion_fixture(self):
        args = SimpleNamespace(work=self.root)
        for direct in (False, True):
            if direct:
                (self.root / "direct").touch()
            folder = self.root / str(direct)
            folder.mkdir()
            _, mods, end = casts.setup_battle(args, 113, folder)
            with zipfile.ZipFile(mods / "cast.pk4") as pack:
                script = pack.read("scripts/control.luau").decode()
            self.assertEqual("b.action_type == 4" in script, direct)
            self.assertEqual("battle.ability_use" in script, direct)
            ticks = casts.sample_ticks(113, direct=direct)
            self.assertEqual(7626 in ticks, direct)
            self.assertGreater(end, max(ticks))

    def test_unsupported_keeps_absent_archives_distinct_from_unassigned_ids(self):
        catalog = {
            "unassigned": [{"id": 139, "name": "Paralyzer", "selection": 123}],
            "effects": [
                {"archive": "BIN/BMAGIC/MAGIC111.EMI", "abilities": []},
                {"archive": "BIN/BMAGIC/MAGIC131.EMI", "abilities": [{"id": 131}]},
            ],
        }
        absent, item = casts.unsupported(catalog)
        self.assertIn("0xffff", absent["reason"])
        self.assertIn("Hourglass", item["reason"])
        self.assertNotIn("id", item)

    def test_reject_mismatched_battle_and_fallback(self):
        archive = "BIN/BMAGIC/MAGIC094.EMI"
        boss = {"image": "emi/boss/boss001/13", "vblank": 6879}
        frost = {"image": "emi/bmagic/magic094/03", "vblank": 7231}
        report = {"reason": "frames reached", "images": [boss, frost]}
        self.assertEqual(casts.archive_tick(report, archive), 7231)
        self.assertIsNone(casts.archive_tick(dict(report, images=[frost]), archive))
        self.assertIsNone(casts.archive_tick(dict(report, reason="failure"), archive))
        report["images"].insert(1, {"image": "emi/bmagic/magic120/03", "vblank": 7167})
        self.assertIsNone(casts.archive_tick(report, archive))

    def test_engine_alias_reuses_overlay(self):
        effect = "BIN/BMAGIC/MAGIC018.EMI"
        image = "emi/bmagic/magic008/00"
        report = {
            "reason": "frames reached",
            "images": [
                {"image": "emi/boss/boss001/13", "vblank": 6879},
                {"image": image, "vblank": 7231},
            ],
        }
        with patch.object(casts, "aliases", return_value={effect: image}):
            self.assertEqual(casts.archive_tick(report, effect), 7231)
            self.assertIsNone(casts.archive_tick(report, "BIN/BMAGIC/MAGIC120.EMI"))

    def test_effect_ranking_rejects_ui_and_flashes(self):
        background = np.zeros((120, 160, 3), dtype=np.int16)
        changed = background.copy()
        changed[20:35, 5:30] = 240
        self.assertEqual(casts.score(changed, background), 0)
        self.assertEqual(casts.score(background + 255, background), 0)
        changed[56:69, 45:69] = 160
        self.assertGreater(casts.score(changed, background), 0)
        Image.new("RGB", (4, 3)).save(self.root / "shot.png")
        with self.assertRaisesRegex(ValueError, "size"):
            casts.frame(self.root / "shot.png")

    def test_enemy_cast_requires_log_scene_boss_and_correct_load_tick(self):
        enemy = casts.ENEMIES[116]
        archive = "BIN/BMAGIC/MAGIC116.EMI"
        report = {
            "reason": "frames reached",
            "proof": enemy.proof,
            "images": [
                {"image": "emi/world01/area067/14", "vblank": 2512},
                {"image": "emi/boss/boss024/16", "vblank": 3128},
                {"image": "emi/bmagic/magic086/03", "vblank": 3480},
                {"image": "emi/bmagic/magic116/03", "vblank": 4680},
            ],
        }
        self.assertEqual(casts.archive_tick(report, archive, enemy=enemy), 4680)
        self.assertIsNone(
            casts.archive_tick(dict(report, proof=""), archive, enemy=enemy)
        )
        for i in [0, 1, 3]:
            images = report["images"].copy()
            images.pop(i)
            self.assertIsNone(
                casts.archive_tick(dict(report, images=images), archive, enemy=enemy)
            )
        report["images"][-1]["vblank"] += 1
        self.assertIsNone(casts.archive_tick(report, archive, enemy=enemy))

    def test_stallion_fixture_leaves_source_card_unchanged(self):
        card = bytearray(0x20000)
        card[0x2000:0x2002] = b"SC"
        card[0x2200] = card[0x2270] = 1
        original = bytes(card)
        variant = casts.stallion_card(original)
        self.assertEqual(bytes(card), original)
        card[0x2200] = card[0x2270] = 6
        self.assertEqual(bytes(card), variant)
        with self.assertRaisesRegex(ValueError, "scenario 1"):
            casts.stallion_card(variant)
        card[0x2200] = 1
        with self.assertRaisesRegex(ValueError, "checksum"):
            casts.stallion_card(bytes(card))

    def test_enemy_replays_continue_past_the_shot(self):
        for ability, enemy in casts.ENEMIES.items():
            self.assertEqual(casts.sample_ticks(ability), (enemy.tick,))
            self.assertLess(enemy.load_tick, enemy.tick)
            self.assertLess(enemy.tick, enemy.end)
        self.assertEqual(casts.sample_ticks(94), casts.TICKS)
        for ability, tick in casts.PICKS.items():
            self.assertIn(tick, casts.sample_ticks(ability))

    def test_fixture_refuses_mixed_builds(self):
        args = SimpleNamespace(
            binary=self.root / "enhanced", work=self.root, disc=self.root / "game.cue"
        )
        for path in (args.binary, self.root / "game.so", args.disc):
            path.write_bytes(b"fixture")
        casts.validate_fixture(args, "route")
        casts.validate_fixture(args, "route")
        args.binary.write_bytes(b"other")
        with self.assertRaisesRegex(ValueError, "fresh"):
            casts.validate_fixture(args, "route")

    def test_field_variants_keep_targets_separate(self):
        with patch.object(casts, "ensure_route") as route:
            route.return_value.read_text.return_value = ""
            revive, steps = casts.field_fixture(77)
            self.assertIn("set_lineup({0,3})", revive)
            self.assertIn("hp=0,status=16384", revive)
            self.assertIn("hold left for 6", steps)
            for ability in (76, 180, 181):
                revive, steps = casts.field_fixture(ability)
                self.assertIn(f"attack={ability},", revive)
                self.assertIn("hp=0,status=16384", revive)
                self.assertIn("hold left for 6", steps)
            gene, steps = casts.field_fixture(151)
            self.assertIn("genes.unlock(0,true)", gene)
            self.assertNotIn("hp=0", gene)
            self.assertNotIn("hold left for 6", steps)
            rei, _ = casts.field_fixture(64)
            self.assertIn("set_lineup({4})", rei)
            self.assertIn("skills.patch(40,", rei)

    def test_field_trace_requires_correct_scene(self):
        archive = "BIN/BMAGIC/MAGIC094.EMI"
        report = {
            "reason": "frames reached",
            "images": [
                {"image": "emi/world00/area029/13", "vblank": 2510},
                {"image": "emi/bmagic/magic094/03", "vblank": 3606},
            ],
        }
        self.assertIsNone(casts.archive_tick(report, archive))
        self.assertEqual(casts.archive_tick(report, archive, field=True), 3606)
