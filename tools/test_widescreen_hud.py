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
from tools.modernize_assets import PNG_SIGNATURE

EXPECTED_PROFILES = {"16:10", "16:9", "18:9", "21:9", "32:9"}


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

    def test_hud_layout_covers_all_aspects_and_continuous_hor_plus(self) -> None:
        layout = tomllib.loads(
            (ROOT / "packs" / "widescreen-hud" / "hud_layout.toml").read_text(
                encoding="utf-8"
            )
        )
        self.assertEqual(layout["schema"], 1)
        self.assertEqual(layout["scaling"], "hor_plus")
        self.assertTrue(layout["hor_plus"]["enabled"])
        self.assertEqual(layout["hor_plus"]["mode"], "continuous")
        self.assertEqual(layout["ui_isolation"]["max_emissive_bleed"], 0.0)
        self.assertIn("ui_dialog", layout["ui_isolation"]["protect_elements"])
        self.assertEqual(
            {p["id"] for p in layout["profiles"]},
            EXPECTED_PROFILES,
        )
        for key in ("battle", "field", "menus"):
            self.assertIn(key, layout["anchors"])
        self.assertIn("ui_dialog", layout["anchors"]["field"])
        self.assertIn("desert_compass", layout["anchors"]["field"])
        self.assertIn("party_status", layout["anchors"]["battle"])
        self.assertIn("command_ring", layout["anchors"]["battle"])
        self.assertIn("camp_menu", layout["anchors"]["menus"])
        self.assertIn("title_screen", layout["anchors"]["menus"])
        self.assertIn("save_screen", layout["anchors"]["menus"])
        for asset_path in layout["skins"].values():
            if isinstance(asset_path, str):
                self.assertIn(asset_path, ASSET_SPECS)

    def test_theme_palette_and_skins(self) -> None:
        theme = tomllib.loads(
            (ROOT / "packs" / "widescreen-hud" / "theme.toml").read_text(
                encoding="utf-8"
            )
        )
        self.assertEqual(theme["schema"], 1)
        self.assertEqual(theme["mode"], "dark")
        for field in ("surface", "border", "accent", "text", "hp_high", "ap_bar"):
            self.assertRegex(theme["palette"][field], r"^#[0-9A-Fa-f]{6}$")
        self.assertEqual(set(theme["skins"].values()), set(ASSET_SPECS))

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


if __name__ == "__main__":
    unittest.main()
