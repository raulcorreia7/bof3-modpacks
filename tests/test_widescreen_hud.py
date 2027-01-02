# SPDX-License-Identifier: LicenseRef-MITNC-1.0
"""Unit tests for the Widescreen UI & HUD pack, skins, and brightmaps default."""

from __future__ import annotations

import hashlib
import struct
import sys
import tempfile
import tomllib
import unittest
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from build import build_data_pack
from tools.generate_widescreen_hud import (
    ASSET_SPECS,
    generate_hud_assets,
    write_hud_assets,
)
from tools.verify import PNG_SIGNATURE

EXPECTED_PROFILES = {"4:3", "16:10", "16:9", "18:9", "21:9", "32:9"}
EXPECTED_LAYOUT_KEYS = {
    "aspect",
    "safe_inset_x",
    "safe_inset_y",
    "battle_anchor_margin_x",
    "battle_anchor_margin_y",
    "dialog_max_width",
    "dialog_bottom_margin",
    "menu_frame_width",
    "menu_frame_height",
    "title_frame_width",
    "save_frame_width",
}
EXPECTED_THEME_UI_KEYS = {
    "style",
    "backdrop",
    "rail",
    "card",
    "card_active",
    "border",
    "accent",
    "text_primary",
    "text_secondary",
    "text_muted",
    "danger",
}
EXPECTED_THEME_TOKEN_KEYS = {
    "surface_elevated",
    "shadow",
    "radius_sm",
    "radius_md",
    "radius_lg",
    "space_xs",
    "space_sm",
    "space_md",
    "space_lg",
}
EXPECTED_THEME_TONE_KEYS = {"info", "success", "warning", "error"}
EXPECTED_THEME_SPRITES = {
    "assets/ui/panel_9slice.png",
    "assets/ui/dialog_frame_9slice.png",
    "assets/ui/gauge_bar_9slice.png",
    "assets/ui/safe_vignette.png",
}


def _read_png_ihdr(data: bytes) -> tuple[int, int, int, int]:
    assert data.startswith(PNG_SIGNATURE)
    length, chunk_type = struct.unpack(">I4s", data[8:16])
    assert chunk_type == b"IHDR" and length == 13
    width, height, bit_depth, color_type, _, _, _ = struct.unpack(
        ">IIBBBBB", data[16:29]
    )
    return width, height, bit_depth, color_type


class WidescreenHudPackTest(unittest.TestCase):
    def test_widescreen_hud_manifest_and_brightmaps_default_enabled(self) -> None:
        ws_mod = tomllib.loads(
            (ROOT / "packs" / "widescreen-hud" / "mod.toml").read_text(encoding="utf-8")
        )
        self.assertEqual(ws_mod["schema"], 1)
        self.assertEqual(ws_mod["id"], "widescreen-hud")
        self.assertEqual(ws_mod["category"], "ui")
        self.assertIs(ws_mod["default_enabled"], True)
        self.assertEqual(ws_mod["ui_layout"], "hud_layout.toml")
        self.assertEqual(ws_mod["theme"], "theme.toml")
        self.assertLessEqual(len(ws_mod["description"].encode()), 128)

        bm_mod = tomllib.loads(
            (ROOT / "packs" / "brightmaps" / "mod.toml").read_text(encoding="utf-8")
        )
        self.assertEqual(bm_mod["schema"], 1)
        self.assertIs(bm_mod["default_enabled"], True)

    def test_hud_layout_matches_enhanced_schema(self) -> None:
        layout = tomllib.loads(
            (ROOT / "packs" / "widescreen-hud" / "hud_layout.toml").read_text(
                encoding="utf-8"
            )
        )
        self.assertEqual(set(layout), {"schema", "defaults", "profiles"})
        self.assertEqual(layout["schema"], 1)
        defaults = layout["defaults"]
        self.assertEqual(set(defaults), EXPECTED_LAYOUT_KEYS - {"aspect"})
        self.assertEqual(set(layout["profiles"]), EXPECTED_PROFILES)
        for name, profile in layout["profiles"].items():
            self.assertEqual(set(profile), EXPECTED_LAYOUT_KEYS, name)
            self.assertGreater(float(profile["aspect"]), 0.0, name)
            for key in (
                "safe_inset_x",
                "safe_inset_y",
                "battle_anchor_margin_x",
                "battle_anchor_margin_y",
                "dialog_bottom_margin",
            ):
                self.assertTrue(0.0 <= float(profile[key]) <= 0.45, f"{name}.{key}")
            for key in (
                "dialog_max_width",
                "menu_frame_width",
                "menu_frame_height",
                "title_frame_width",
                "save_frame_width",
            ):
                self.assertTrue(0.1 <= float(profile[key]) <= 1.0, f"{name}.{key}")

    def test_theme_matches_enhanced_schema1(self) -> None:
        theme = tomllib.loads(
            (ROOT / "packs" / "widescreen-hud" / "theme.toml").read_text(
                encoding="utf-8"
            )
        )
        self.assertEqual(set(theme), {"schema", "ui", "tokens", "tones", "textures"})
        self.assertEqual(theme["schema"], 1)
        ui = theme["ui"]
        self.assertEqual(set(ui), EXPECTED_THEME_UI_KEYS)
        self.assertEqual(ui["style"], "modern")
        for key in EXPECTED_THEME_UI_KEYS - {"style"}:
            self.assertIs(type(ui[key]), int, key)
            self.assertTrue(0 <= ui[key] <= 0xFFFFFF, key)
        tokens = theme["tokens"]
        self.assertEqual(set(tokens), EXPECTED_THEME_TOKEN_KEYS)
        for key in ("surface_elevated", "shadow"):
            self.assertIs(type(tokens[key]), int, key)
            self.assertTrue(0 <= tokens[key] <= 0xFFFFFF, key)
        tones = theme["tones"]
        self.assertEqual(set(tones), EXPECTED_THEME_TONE_KEYS)
        for key in EXPECTED_THEME_TONE_KEYS:
            self.assertIs(type(tones[key]), int, key)
            self.assertTrue(0 <= tones[key] <= 0xFFFFFF, key)
        textures = theme["textures"]
        self.assertEqual(set(textures), {"panel", "card", "button", "banner"})
        for key in ("panel", "card", "button"):
            entry = textures[key]
            self.assertIsInstance(entry, dict, key)
            self.assertIn(entry["sprite"], ASSET_SPECS)
            self.assertTrue(0.0 <= float(entry["border"]) <= 256.0)
        self.assertIn(textures["banner"], ASSET_SPECS)
        bound = {
            textures["panel"]["sprite"],
            textures["card"]["sprite"],
            textures["button"]["sprite"],
            textures["banner"],
        }
        self.assertEqual(bound, EXPECTED_THEME_SPRITES)

    def test_generated_pngs_are_valid_rgba_and_deterministic(self) -> None:
        first = generate_hud_assets()
        second = generate_hud_assets()
        self.assertEqual(set(first), set(ASSET_SPECS))
        for path, (exp_w, exp_h) in ASSET_SPECS.items():
            data = first[path]
            self.assertEqual(data, second[path], f"Non-deterministic PNG: {path}")
            w, h, depth, color_type = _read_png_ihdr(data)
            self.assertEqual((w, h, depth, color_type), (exp_w, exp_h, 8, 6))

    def test_dual_build_pack_reproducible(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            p1 = build_data_pack(tmp_path / "run1", "widescreen-hud")
            p2 = build_data_pack(tmp_path / "run2", "widescreen-hud")
            h1 = hashlib.sha256(p1.read_bytes()).hexdigest()
            h2 = hashlib.sha256(p2.read_bytes()).hexdigest()
            self.assertEqual(h1, h2)

            with zipfile.ZipFile(p1) as zf:
                self.assertIsNone(zf.testzip())
                names = set(zf.namelist())
                for expected in (
                    "mod.toml",
                    "hud_layout.toml",
                    "theme.toml",
                    "README.md",
                    *ASSET_SPECS.keys(),
                ):
                    self.assertIn(expected, names)

            out_dir = tmp_path / "cli"
            cli_pk4 = tmp_path / "cli.pk4"
            write_hud_assets(out_dir, pack_path=cli_pk4)
            self.assertEqual(hashlib.sha256(cli_pk4.read_bytes()).hexdigest(), h1)


class WidescreenHudHiDpiTest(unittest.TestCase):
    def test_4x_hidpi_dimensions_borders_and_zip_pack(self) -> None:
        self.assertEqual(
            ASSET_SPECS,
            {
                "assets/ui/panel_9slice.png": (256, 256),
                "assets/ui/dialog_frame_9slice.png": (384, 384),
                "assets/ui/gauge_bar_9slice.png": (192, 64),
                "assets/ui/cursor_accent.png": (128, 128),
                "assets/ui/safe_vignette.png": (512, 256),
            },
        )
        theme = tomllib.loads(
            (ROOT / "packs" / "widescreen-hud" / "theme.toml").read_text(
                encoding="utf-8"
            )
        )
        textures = theme["textures"]
        self.assertEqual(
            {k: textures[k]["border"] for k in ("panel", "card", "button")},
            {"panel": 48, "card": 64, "button": 24},
        )
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            built = build_data_pack(tmp_path / "build", "widescreen-hud")
            self.assertEqual(built.name, "widescreen-hud.zip")
            cli_zip = tmp_path / "widescreen-hud.zip"
            write_hud_assets(tmp_path / "cli", pack_path=cli_zip)
            self.assertEqual(built.read_bytes(), cli_zip.read_bytes())


if __name__ == "__main__":
    unittest.main()
