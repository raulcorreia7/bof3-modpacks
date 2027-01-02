# SPDX-License-Identifier: LicenseRef-MITNC-1.0
"""Unit tests for tools/generate_brightmaps.py and packs/brightmaps/ declarative rules."""

from __future__ import annotations

import hashlib
import json
import math
import shutil
import sys
import tempfile
import tomllib
import unittest
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from tests.test_modernize_assets import assert_rejects_movie_asset, solid_rgba
from tools.generate_brightmaps import (
    DEFAULT_RULES_INDEX,
    BrightmapOptions,
    clamp_hdr_gain,
    generate_brightmap,
    generate_directory,
    load_brightmap_config,
    select_rules,
    srgb_to_linear,
)
from tools.modernize_assets import encode_png_pure, read_png_pure


def _solid_rgba(width: int, height: int, r: int, g: int, b: int, a: int = 255) -> bytes:
    return solid_rgba(width, height, (r, g, b, a))


def _make_sprite(
    width: int,
    height: int,
    bg: tuple[int, int, int, int],
    spots: list[tuple[int, int, int, int, tuple[int, int, int, int]]],
) -> bytearray:
    buf = bytearray(bytes(bg) * (width * height))
    for x0, y0, x1, y1, color in spots:
        for y in range(y0, y1):
            for x in range(x0, x1):
                p = (y * width + x) * 4
                buf[p : p + 4] = bytes(color)
    return buf


class BrightmapsTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.config = load_brightmap_config(DEFAULT_RULES_INDEX)

    def test_all_13_rule_files_loaded(self) -> None:
        self.assertEqual(len(self.config.rule_files), 13)
        self.assertEqual(len(self.config.rules), 41)
        expected_ids = {
            "chrysm-crystals",
            "flames-and-lanterns",
            "lava-and-embers",
            "beacons-and-windows",
            "scifi-consoles",
            "shrines-and-springs",
            "battle-spells",
            "dragon-forms-and-breath",
            "boss-cores-and-auras",
            "world-map-and-camp",
            "hud-ui-and-icons",
            "fairies-and-minigames",
            "water-caustics-and-portals",
        }
        self.assertEqual({p.stem for p in self.config.rule_files}, expected_ids)

    def test_active_rules_emit_on_target_colors(self) -> None:
        cases = [
            ("campfire.png", (255, 160, 40, 255), "warm-flame"),
            ("torch_sconce.png", (255, 140, 30, 255), "warm-flame"),
            ("brazier.png", (255, 180, 50, 255), "warm-flame"),
            ("volcano_lava.png", (255, 70, 20, 255), "lava-magma"),
            ("magma_ember.png", (255, 190, 45, 255), "volcano-ember"),
            ("rhapala_lighthouse.png", (255, 222, 130, 255), "lighthouse-beacon"),
            ("glowing_window.png", (255, 215, 125, 255), "glowing-window"),
            ("caer_xhan_console.png", (60, 220, 255, 255), "console-cyan"),
            ("myria_ready_light.png", (70, 245, 145, 255), "console-emerald"),
            ("myria_alert_led.png", (255, 60, 140, 255), "console-alert"),
            ("save_diary.png", (255, 220, 100, 255), "save-diary"),
            ("healing_spring.png", (80, 240, 195, 255), "healing-spring"),
            ("dragon_shrine.png", (250, 225, 110, 255), "dragon-shrine"),
            ("teleporter_pad.png", (175, 120, 255, 255), "teleporter"),
            ("spell_fire.png", (255, 110, 25, 255), "spell-fire"),
            ("spell_frost.png", (120, 225, 255, 255), "spell-frost"),
            ("spell_thunder.png", (130, 210, 255, 255), "spell-thunder"),
            ("spell_holy.png", (255, 240, 145, 255), "spell-holy"),
            ("spell_earth.png", (235, 155, 55, 255), "spell-earth"),
            ("spell_wind.png", (110, 240, 210, 255), "spell-wind"),
            ("spell_dragon.png", (190, 120, 255, 255), "spell-dragon"),
            ("dragon_form.png", (185, 130, 255, 255), "dragon-scales-aura"),
            ("flame_breath.png", (255, 105, 30, 255), "dragon-breath-flame"),
            ("frost_breath.png", (110, 230, 255, 255), "dragon-breath-frost"),
            ("thunder_breath.png", (120, 215, 255, 255), "dragon-breath-thunder"),
            ("dragon_gene.png", (95, 240, 255, 255), "dragon-gene-gem"),
            ("boss_core.png", (255, 95, 190, 255), "boss-energy-core"),
            ("boss_aura.png", (255, 120, 45, 255), "boss-aura-phase"),
            ("weakpoint.png", (255, 220, 75, 255), "boss-weakpoint-sigil"),
            ("world_town.png", (255, 212, 118, 255), "world-beacon-town"),
            ("map_shrine.png", (90, 220, 255, 255), "world-shrine-marker"),
            ("camp_hearth.png", (255, 145, 45, 255), "camp-hearth-and-tent"),
            ("faerie_wing.png", (175, 250, 140, 255), "faerie-wings-and-dust"),
            ("fishing_lure.png", (105, 240, 220, 255), "fishing-lure-and-splash"),
            ("minigame_light.png", (255, 200, 75, 255), "minigame-marker-light"),
            ("water_caustic.png", (130, 225, 255, 255), "water-caustic-shimmer"),
            ("glow_pool.png", (70, 240, 195, 255), "water-bioluminescent"),
            ("portal_rift.png", (170, 115, 255, 255), "planar-portal-rift"),
        ]
        for filename, rgba_color, expected_rule in cases:
            with self.subTest(filename=filename, rule=expected_rule):
                px = _solid_rgba(4, 4, *rgba_color)
                out, status, matched, _, lit = generate_brightmap(
                    4, 4, px, rel_path=filename, config=self.config
                )
                self.assertEqual(status, "matched")
                self.assertIn(expected_rule, matched)
                self.assertEqual(lit, 16)
                self.assertTrue(any(out))

    def test_hue_locked_chrysm_and_dragon_gene(self) -> None:
        for filename, rgba_color in (
            ("chrysm_campfire.png", (255, 160, 40, 255)),
            ("dauna_chrysm.png", (64, 220, 240, 255)),
        ):
            with self.subTest(filename=filename):
                px = _solid_rgba(4, 4, *rgba_color)
                out, status, _matched, _, lit = generate_brightmap(
                    4, 4, px, rel_path=filename, config=self.config
                )
                self.assertEqual(status, "matched_unlit")
                self.assertEqual(lit, 0)
                self.assertFalse(any(out))

        for filename, color, expected_rule in (
            ("dauna_chrysm.png", (170, 90, 245), "chrysm-crystal"),
            ("chrysm_shard.png", (190, 100, 250), "chrysm-shard"),
        ):
            with self.subTest(filename=filename):
                out, status, matched, _, lit = generate_brightmap(
                    4,
                    4,
                    _solid_rgba(4, 4, *color, 255),
                    rel_path=filename,
                    config=self.config,
                    hdr_gain=4,
                )
                self.assertEqual(status, "matched")
                self.assertEqual(matched, (expected_rule,))
                self.assertEqual(lit, 16)
                linear = [srgb_to_linear(c / 255) for c in color]
                scale = max(out[:3]) / max(linear)
                self.assertGreater(scale, 0)
                self.assertLessEqual(scale, 0.72 * 255 + 1)
                for channel, component in zip(out[:3], linear, strict=True):
                    self.assertAlmostEqual(channel, component * scale, delta=1)

        for color in ((180, 90, 240), (0, 255, 180)):
            out, status, matched, _, lit = generate_brightmap(
                4,
                4,
                _solid_rgba(4, 4, *color),
                rel_path="chrysm_dragon_gene.png",
                config=self.config,
                hdr_gain=4,
            )
            self.assertEqual(status, "matched")
            self.assertEqual(matched, ("dragon-gene-gem",))
            self.assertEqual(lit, 16)
            linear = [srgb_to_linear(c / 255) for c in color]
            for channel, component in zip(out[:3], linear, strict=True):
                self.assertAlmostEqual(
                    channel, component * max(out[:3]) / max(linear), delta=1
                )

    def test_ui_icon_rules_override_emission(self):
        for name, color, expected in (
            ("element_icon.png", (80, 220, 255, 255), "icon-elemental-orb"),
            ("rare_icon.png", (255, 225, 105, 255), "icon-rare-glint"),
            ("hp_warning.png", (255, 55, 70, 255), "icon-warning-pulse"),
        ):
            path = "campfire_" + name
            self.assertEqual(select_rules(path, self.config)[1][0].id, expected)
            out, _, _, gain, lit = generate_brightmap(
                1, 1, bytes(color), rel_path=path, config=self.config
            )
            self.assertEqual((gain, lit), (0, 0))
            self.assertFalse(any(out))

    def test_compound_specificity_and_token_boundaries(self) -> None:
        mode, rules = select_rules("dragon_shrine.png", self.config)
        self.assertEqual(mode, "matched")
        self.assertEqual([r.id for r in rules], ["dragon-shrine"])

        mode_tex, _ = select_rules("texture_01.png", self.config)
        self.assertEqual(mode_tex, "auto")

        mode_ruin, _ = select_rules("ruin_wall.png", self.config)
        self.assertEqual(mode_ruin, "auto")

        mode_win, win_rules = select_rules("rhapala_window.png", self.config)
        self.assertEqual(mode_win, "matched")
        self.assertIn("glowing-window", [r.id for r in win_rules])

    def test_non_emissive_spells_excluded(self) -> None:
        for spell in (
            "Influence",
            "Sleep",
            "Silence",
            "Blind",
            "Confuse",
            "Poison",
            "Smoke",
        ):
            with self.subTest(spell=spell):
                filename = f"spell_{spell.lower()}.png"
                px = _solid_rgba(4, 4, 255, 160, 40, 255)
                out, status, matched, _, lit = generate_brightmap(
                    4, 4, px, rel_path=filename, config=self.config
                )
                self.assertEqual(status, "excluded")
                self.assertEqual(matched, ())
                self.assertEqual(lit, 0)
                self.assertFalse(any(out))

    def test_ui_and_flat_white_never_emit(self) -> None:
        # Pure flat white UI box (unnamed)
        white = _solid_rgba(8, 8, 252, 252, 252, 255)
        out_white, status_white, _, _, lit_white = generate_brightmap(
            8, 8, white, rel_path="panel_01.png", config=self.config
        )
        self.assertEqual(status_white, "ui_suppressed")
        self.assertEqual(lit_white, 0)
        self.assertFalse(any(out_white))

        # Classic white text on dark blue dialog box
        dialog = _make_sprite(
            8,
            8,
            (22, 48, 128, 255),
            [(1, 2, 7, 6, (250, 250, 250, 255))],
        )
        out_dlg, _, _, _, lit_dlg = generate_brightmap(
            8, 8, dialog, rel_path="scene_09.png", config=self.config
        )
        self.assertEqual(lit_dlg, 0)
        self.assertFalse(any(out_dlg))

        # Explicit UI filenames blocked even with saturated orange pixels
        for name in ("ui_dialog.png", "font_atlas.png", "hud_bar.png", "textbox.png"):
            px = _solid_rgba(4, 4, 255, 170, 30, 255)
            out_ui, status_ui, _, _, lit_ui = generate_brightmap(
                4, 4, px, rel_path=name, config=self.config
            )
            self.assertEqual(status_ui, "excluded")
            self.assertEqual(lit_ui, 0)
            self.assertFalse(any(out_ui))

        # Transparent saturated pixels blocked
        transparent = _solid_rgba(4, 4, 255, 170, 30, 0)
        out_tr, _, _, _, lit_tr = generate_brightmap(
            4, 4, transparent, rel_path="campfire.png", config=self.config
        )
        self.assertEqual(lit_tr, 0)
        self.assertFalse(any(out_tr))

        # Even inside a matched lighthouse beacon, pure flat-white center stays blocked
        beacon = _make_sprite(
            4,
            1,
            (255, 255, 255, 255),
            [(0, 0, 2, 1, (255, 210, 110, 255))],
        )
        out_beacon, _, _, _, lit_beacon = generate_brightmap(
            4, 1, beacon, rel_path="rhapala_lighthouse.png", config=self.config
        )
        self.assertEqual(lit_beacon, 2)
        self.assertGreater(out_beacon[0], 0)
        self.assertEqual(tuple(out_beacon[6:12]), (0, 0, 0, 0, 0, 0))

    def test_dark_console_small_leds_still_emit(self) -> None:
        # 80%+ dark neutral steel with bright cyan LEDs in center
        console = _make_sprite(
            8,
            8,
            (28, 32, 38, 255),
            [(3, 3, 5, 5, (50, 225, 255, 255))],
        )
        out, status, matched, _, lit = generate_brightmap(
            8, 8, console, rel_path="unnamed_panel_77.png", config=self.config
        )
        self.assertEqual(status, "auto")
        self.assertEqual(lit, 4)
        self.assertTrue(matched)
        self.assertTrue(any(out))

    def test_hdr_gain_clamping_and_non_finite_rejection(self) -> None:
        prot = self.config.protection
        self.assertEqual(clamp_hdr_gain(-3.0, prot), prot.hdr_gain_min)
        self.assertEqual(clamp_hdr_gain(99.0, prot), prot.hdr_gain_max)
        with self.assertRaises(ValueError):
            clamp_hdr_gain(math.nan, prot)
        with self.assertRaises(ValueError):
            clamp_hdr_gain(math.inf, prot)

        px = _solid_rgba(2, 2, 240, 140, 30, 255)
        out_zero, _, _, eff_zero, lit_zero = generate_brightmap(
            2, 2, px, rel_path="campfire.png", config=self.config, hdr_gain=0.0
        )
        self.assertEqual(eff_zero, 0.0)
        self.assertEqual(lit_zero, 0)
        self.assertFalse(any(out_zero))

        out_low, _, _, eff_low, _ = generate_brightmap(
            2, 2, px, rel_path="campfire.png", config=self.config, hdr_gain=0.5
        )
        out_high, _, _, eff_high, _ = generate_brightmap(
            2, 2, px, rel_path="campfire.png", config=self.config, hdr_gain=100.0
        )
        self.assertEqual(eff_high, prot.hdr_gain_max)
        self.assertGreater(eff_high, eff_low)
        self.assertGreater(out_high[0], out_low[0])
        self.assertLessEqual(max(out_high), 255)

    def test_cli_suffixes_preview_dedup_and_deterministic_pk4(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            src = root / "src"
            src.mkdir()
            flame = _make_sprite(
                8, 8, (30, 22, 18, 255), [(2, 2, 6, 6, (255, 145, 30, 255))]
            )
            chrysm = _make_sprite(
                8, 8, (24, 32, 42, 255), [(2, 1, 6, 7, (60, 225, 245, 255))]
            )
            ui = _solid_rgba(8, 8, 250, 250, 250, 255)
            flame_png = encode_png_pure(8, 8, flame, rgba=True)
            (src / "campfire_a.png").write_bytes(flame_png)
            (src / "campfire_b.png").write_bytes(flame_png)  # duplicate pixels
            (src / "dauna_chrysm.png").write_bytes(
                encode_png_pure(8, 8, chrysm, rgba=True)
            )
            (src / "ui_dialog.png").write_bytes(encode_png_pure(8, 8, ui, rgba=True))

            pk4_a = root / "a.pk4"
            pk4_b = root / "b.pk4"
            res_a = generate_directory(
                src,
                root / "out_a",
                BrightmapOptions(
                    suffix="_e", preview=True, pack_out=pk4_a, pure_python=True
                ),
            )
            res_b = generate_directory(
                src,
                root / "out_b",
                BrightmapOptions(
                    suffix="_e", preview=True, pack_out=pk4_b, pure_python=True
                ),
            )
            self.assertEqual(res_a, res_b)
            self.assertEqual(
                hashlib.sha256(pk4_a.read_bytes()).hexdigest(),
                hashlib.sha256(pk4_b.read_bytes()).hexdigest(),
            )
            self.assertTrue((root / "out_a" / "campfire_a_e.png").is_file())
            chrysm_out = root / "out_a" / "dauna_chrysm_e.png"
            self.assertEqual(read_png_pure(chrysm_out)[2], _solid_rgba(8, 8, 0, 0, 0))
            preview_path = root / "out_a" / "brightmaps_preview.png"
            self.assertTrue(preview_path.is_file())
            pw, ph, p_rgba = read_png_pure(preview_path)
            # 3 columns >= 64*3 wide, 4 rows >= 64*4 tall
            self.assertGreaterEqual(pw, 192)
            self.assertGreaterEqual(ph, 256)
            self.assertTrue(any(p_rgba))

            # Verify _brightmap suffix mode
            generate_directory(
                src,
                root / "out_bm",
                BrightmapOptions(suffix="_brightmap", pure_python=True),
            )
            self.assertTrue((root / "out_bm" / "campfire_a_brightmap.png").is_file())

            with zipfile.ZipFile(pk4_a) as zf:
                names = set(zf.namelist())
                self.assertIn("mod.toml", names)
                self.assertIn("brightmaps.toml", names)
                self.assertIn("mapping.toml", names)
                self.assertIn("brightmaps-manifest.toml", names)
                media = sorted(n for n in names if n.startswith("media/emissive/"))
                # campfire_a and campfire_b deduplicate to one map + chrysm + ui = 3
                self.assertEqual(len(media), 3)
                manifest = tomllib.loads(zf.read("brightmaps-manifest.toml").decode())
                self.assertEqual(manifest["schema"], 1)
                self.assertEqual(manifest["source_files"], 4)
                self.assertEqual(manifest["unique_maps"], 3)

    def test_all_categories_generates_pbr_companions_and_report(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            src = root / "src"
            src.mkdir()
            (src / "dragon_form.png").write_bytes(
                encode_png_pure(
                    8,
                    8,
                    _make_sprite(
                        8, 8, (28, 22, 42, 255), [(2, 2, 6, 6, (185, 130, 255, 255))]
                    ),
                    rgba=True,
                )
            )
            (src / "portal_rift.png").write_bytes(
                encode_png_pure(
                    8,
                    8,
                    _make_sprite(
                        8, 8, (18, 24, 38, 255), [(1, 1, 7, 7, (170, 115, 255, 255))]
                    ),
                    rgba=True,
                )
            )
            (src / "ui_dialog.png").write_bytes(
                encode_png_pure(8, 8, _solid_rgba(8, 8, 250, 250, 250, 255), rgba=True)
            )

            pk4_a = root / "all_a.pk4"
            pk4_b = root / "all_b.pk4"
            res_a = generate_directory(
                src,
                root / "out_a",
                BrightmapOptions(all_categories=True, pack_out=pk4_a, pure_python=True),
            )
            res_b = generate_directory(
                src,
                root / "out_b",
                BrightmapOptions(all_categories=True, pack_out=pk4_b, pure_python=True),
            )
            self.assertEqual(res_a, res_b)
            self.assertEqual(
                hashlib.sha256(pk4_a.read_bytes()).hexdigest(),
                hashlib.sha256(pk4_b.read_bytes()).hexdigest(),
            )
            for stem in ("dragon_form", "portal_rift", "ui_dialog"):
                self.assertTrue((root / "out_a" / f"{stem}_e.png").is_file())
                self.assertTrue((root / "out_a" / f"{stem}_n.png").is_file())
                self.assertTrue((root / "out_a" / f"{stem}_orm.png").is_file())

            report_a = (root / "out_a" / "brightmaps-report.json").read_bytes()
            report_b = (root / "out_b" / "brightmaps-report.json").read_bytes()
            self.assertEqual(report_a, report_b)
            report = json.loads(report_a.decode())
            self.assertEqual(report["schema"], 1)
            self.assertIs(report["all_categories"], True)
            self.assertEqual(report["rule_files_count"], 13)
            self.assertEqual(report["rules_count"], 41)
            self.assertEqual(report["total_files"], 3)
            self.assertEqual(report["unique_maps"], 3)
            self.assertEqual(report["category_counts"]["dragon-forms-and-breath"], 1)
            self.assertEqual(report["category_counts"]["water-caustics-and-portals"], 1)
            self.assertEqual(report["status_counts"]["excluded"], 1)

            with zipfile.ZipFile(pk4_a) as zf:
                names = set(zf.namelist())
                self.assertIn("brightmaps-report.json", names)
                self.assertEqual(len([n for n in names if n.startswith("rules/")]), 13)
                self.assertEqual(
                    len([n for n in names if n.startswith("media/emissive/")]), 3
                )
                self.assertEqual(
                    len([n for n in names if n.startswith("media/normals/")]), 3
                )
                self.assertEqual(
                    len([n for n in names if n.startswith("media/orm/")]), 3
                )

    def test_rejects_invalid_area_shadow_and_missing_emitter(self):
        folder = Path(self.enterContext(tempfile.TemporaryDirectory())) / "rules"
        shutil.copytree(DEFAULT_RULES_INDEX.parent, folder)
        path = folder / "mapping.toml"
        original = path.read_text()
        for key, value in (("shadow_strength", "1.5"), ("emitter_profile", '""')):
            lines = original.splitlines()
            index = next(
                i for i, line in enumerate(lines) if line.startswith(key + " =")
            )
            lines[index] = f"{key} = {value}"
            path.write_text("\n".join(lines))
            with self.assertRaisesRegex(ValueError, "lighting or shadow"):
                load_brightmap_config(folder / DEFAULT_RULES_INDEX.name)

    def test_native_key_maps_and_blue_light_mask(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        src = root / "src" / "spell_frost"
        src.mkdir(parents=True)
        key = "tex-2x2-1234567890abcdef"
        (src / f"{key}.png").write_bytes(
            encode_png_pure(2, 2, _solid_rgba(2, 2, 0, 225, 255), rgba=True)
        )
        pack = root / "test.zip"
        generate_directory(
            src.parent,
            root / "out",
            BrightmapOptions(all_categories=True, pack_out=pack),
        )
        with zipfile.ZipFile(pack) as archive:
            for folder in ("normals", "orm"):
                self.assertIn(f"media/{folder}/{key}.png", archive.namelist())
            self.assertIn(f"media/emissive/{key}_e.png", archive.namelist())
        mask = read_png_pure(root / "out" / "spell_frost" / f"{key}_e.png")[2]
        self.assertGreater(mask[0], 0)
        self.assertEqual(mask[0], mask[2])

    def test_rejects_forbidden_movie_assets(self) -> None:
        assert_rejects_movie_asset(self, generate_directory)

    def test_mapping_toml_cross_references_and_ui_isolation(self) -> None:
        mapping_path = ROOT / "packs" / "brightmaps" / "mapping.toml"
        mapping = tomllib.loads(mapping_path.read_text(encoding="utf-8"))
        self.assertEqual(mapping["schema"], 1)
        self.assertNotIn("atmosphere_pack", mapping)
        self.assertEqual(mapping["ui_isolation"]["max_emissive_bleed"], 0.0)
        self.assertEqual(mapping["hdr_budgets"]["ui_max"], 0.0)
        self.assertEqual(len({a["id"] for a in mapping["areas"]}), 8)
        known_rules = {r.id for r in self.config.rules}
        for area in mapping["areas"]:
            self.assertNotIn("atmosphere_file", area)
            self.assertTrue(area["atmosphere_preset"])
            self.assertTrue(set(area["brightmap_rules"]) <= known_rules)
            self.assertGreaterEqual(area["shadow_strength"], 0.0)
            self.assertLessEqual(area["shadow_strength"], 1.0)
            self.assertGreaterEqual(area["shadow_softness"], 0.0)
            self.assertLessEqual(area["shadow_softness"], 1.0)
            self.assertGreaterEqual(area["reflection_strength"], 0.0)
            self.assertLessEqual(area["reflection_strength"], 1.0)
            self.assertGreaterEqual(area["reflection_ripple"], 0.0)
            self.assertLessEqual(area["reflection_ripple"], 1.0)

        zone_ids = {z["id"] for z in mapping["reflection_zones"]}
        self.assertEqual(
            zone_ids,
            {
                "rhapala",
                "windia-fountains",
                "cedar-woods-streams",
                "healing-springs",
                "caer-xhan-myria-glass",
                "dauna-wet-rock",
            },
        )
        particle_ids = {p["id"] for p in mapping["weather_particles"]}
        self.assertEqual(
            particle_ids,
            {
                "fireflies",
                "embers",
                "dust_motes",
                "chrysm_sparkles",
                "rain",
                "snow",
                "desert_sand",
            },
        )

        self.assertEqual(
            {cat["id"] for cat in mapping["categories"]},
            {p.stem for p in self.config.rule_files},
        )
        for cat in mapping["categories"]:
            self.assertTrue(
                (ROOT / "packs" / "brightmaps" / cat["rule_file"]).is_file()
            )
            self.assertEqual(
                set(cat["companion_maps"]), {"_e.png", "_n.png", "_orm.png"}
            )
        self.assertEqual(mapping["hdr_budgets"]["hud_icon_accent_max"], 0.0)
        self.assertEqual(mapping["hdr_budgets"]["chrysm_crystal_max"], 0.72)


if __name__ == "__main__":
    unittest.main()
