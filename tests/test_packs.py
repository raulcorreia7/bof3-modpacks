"""Check the archive layout and bundle manifests in the release packs."""

import re
import subprocess
import sys
import tomllib
import zipfile
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from build import (
    BUNDLE_DIR,
    DATA_PACKS,
    DESCRIPTIONS,
    FONT_LOCALES,
    LOCALE_NAMES,
    LOCALES,
    PACKS,
    ROOT,
    validate_data_entry,
    validate_entry,
)


def check_archive_layout() -> None:
    for path in (
        "preview.png",
        "profile.toml",
        "scripts/plugin.luau",
        "assets/plugin.Luau",
        "assets/../escaped.png",
    ):
        try:
            validate_entry(path)
        except ValueError:
            continue
        raise AssertionError(f"Accepted an invalid archive path: {path}")


def main(output: Path) -> None:
    check_archive_layout()
    RETIRED_PACKS = {
        "themes",
        "haptic-feedback",
        "second-wind",
        "shared-training",
        "field-triage",
        "master-guard",
        "tactical-hard",
        "modern-atmosphere",
        "battle-chain",
        "elite-affixes",
        "seeded-remix",
    }
    pack_dirs = {p.name for p in (ROOT / "packs").iterdir() if p.is_dir()}
    assert pack_dirs == set(DATA_PACKS)
    assert RETIRED_PACKS.isdisjoint(set(PACKS) | set(DATA_PACKS))
    assert RETIRED_PACKS.isdisjoint(pack_dirs)
    expected_pk4s = {filename for _, filename in PACKS.values()} | {
        f"{key}.pk4" for key in DATA_PACKS
    }
    assert len(expected_pk4s) == 3
    actual_pk4s = {path.name for path in output.glob("*.pk4")}
    assert actual_pk4s == expected_pk4s
    assert RETIRED_PACKS.isdisjoint({path.stem for path in output.glob("*.pk4")})
    for key, (name, filename) in PACKS.items():
        root = ROOT / "locales"
        with zipfile.ZipFile(output / filename) as pack:
            assert pack.testzip() is None
            for path in pack.namelist():
                validate_entry(path)
            manifest = tomllib.loads(pack.read("mod.toml").decode())
            expected_manifest = {
                "schema": 1,
                "id": key,
                "name": name,
                "version": "1.0.0",
                "category": "language",
                "description": DESCRIPTIONS[key],
            }
            expected_manifest["languages"] = [
                {
                    "id": locale_key,
                    "name": LOCALE_NAMES[locale_key],
                    **({"font": True} if LOCALES[locale_key] in FONT_LOCALES else {}),
                }
                for locale_key in sorted(LOCALES)
            ]
            assert manifest == expected_manifest
            assert 0 < len(manifest["description"].encode()) <= 128
            assert type(manifest["schema"]) is int

            expected = {"mod.toml", "README.md"}
            # Entry set only; source bytes and glyphs are checked in test_locales.py.
            for locale in LOCALES.values():
                code = locale.lower()
                expected.add(f"{BUNDLE_DIR}/{code}.toml")
                expected.add(f"{BUNDLE_DIR}/{code}/game_data.toml")
                if locale in FONT_LOCALES:
                    expected.update(
                        (
                            f"{BUNDLE_DIR}/{code}.hex",
                            f"{BUNDLE_DIR}/{code}-font-license.txt",
                        )
                    )
            assert pack.namelist() == sorted(expected)
            assert pack.read("README.md") == (root / "README.md").read_bytes()

    EXPECTED_ATMOSPHERE_PRESETS = {
        "dauna-mine",
        "cedar-woods",
        "rhapala",
        "desert",
        "volcano",
        "caer-xhan",
        "camp-night",
    }
    HEX_RGB_RE = re.compile(r"^#[0-9A-Fa-f]{6}$")

    EXPECTED_BRIGHTMAP_RULE_FILES = {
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
    EXPECTED_BRIGHTMAP_RULES = {
        "chrysm-crystal",
        "chrysm-shard",
        "warm-flame",
        "lava-magma",
        "volcano-ember",
        "lighthouse-beacon",
        "glowing-window",
        "console-cyan",
        "console-emerald",
        "console-alert",
        "save-diary",
        "healing-spring",
        "dragon-shrine",
        "teleporter",
        "spell-fire",
        "spell-frost",
        "spell-thunder",
        "spell-holy",
        "spell-earth",
        "spell-wind",
        "spell-dragon",
        "dragon-scales-aura",
        "dragon-breath-flame",
        "dragon-breath-frost",
        "dragon-breath-thunder",
        "dragon-gene-gem",
        "boss-energy-core",
        "boss-aura-phase",
        "boss-weakpoint-sigil",
        "world-beacon-town",
        "world-shrine-marker",
        "camp-hearth-and-tent",
        "icon-elemental-orb",
        "icon-rare-glint",
        "icon-warning-pulse",
        "faerie-wings-and-dust",
        "fishing-lure-and-splash",
        "minigame-marker-light",
        "water-caustic-shimmer",
        "water-bioluminescent",
        "planar-portal-rift",
    }
    EXPECTED_EXCLUDED_SPELLS = {"Influence", "Sleep", "Silence"}
    EXPECTED_REFLECTION_ZONES = {
        "rhapala",
        "windia-fountains",
        "cedar-woods-streams",
        "healing-springs",
        "caer-xhan-myria-glass",
        "dauna-wet-rock",
    }
    EXPECTED_WEATHER_PARTICLES = {
        "fireflies",
        "embers",
        "dust_motes",
        "chrysm_sparkles",
        "rain",
        "snow",
        "desert_sand",
    }
    EXPECTED_WIDESCREEN_PROFILES = {"4:3", "16:10", "16:9", "18:9", "21:9", "32:9"}
    EXPECTED_WIDESCREEN_SKINS = {
        "assets/ui/panel_9slice.png",
        "assets/ui/dialog_frame_9slice.png",
        "assets/ui/gauge_bar_9slice.png",
        "assets/ui/cursor_accent.png",
        "assets/ui/safe_vignette.png",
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

    for key in DATA_PACKS:
        with zipfile.ZipFile(output / f"{key}.pk4") as pack:
            assert pack.testzip() is None
            names = pack.namelist()
            for path in names:
                validate_data_entry(path)
            manifest = tomllib.loads(pack.read("mod.toml").decode())
            assert manifest["schema"] == 1
            assert manifest["id"] == key
            assert 0 < len(manifest["description"].encode()) <= 128

            if manifest["category"] == "brightmaps":
                assert manifest["default_enabled"] is True
                assert manifest["brightmaps"] == "brightmaps.toml"
                assert manifest["mapping"] == "mapping.toml"
                index = tomllib.loads(pack.read("brightmaps.toml").decode())
                assert index["schema"] == 1
                assert index["mapping"] == "mapping.toml"
                rule_rows = index["rule_files"]
                assert {row["id"] for row in rule_rows} == EXPECTED_BRIGHTMAP_RULE_FILES

                seen_rules: set[str] = set()
                excluded_spells: set[str] = set()
                for row in rule_rows:
                    doc = tomllib.loads(pack.read(row["file"]).decode())
                    assert doc["schema"] == 1
                    assert doc["id"] == row["id"]
                    for rule in doc["rules"]:
                        seen_rules.add(rule["id"])
                        assert HEX_RGB_RE.match(rule["tint_rgb"])
                        assert 0.0 <= rule["min_saturation"] <= 1.0
                        assert 0.0 <= rule["min_luma"] <= 1.0
                        assert (
                            0.0 <= rule["gain"] <= index["protection"]["hdr_gain_max"]
                        )
                        for lo, hi in rule["hue_ranges"]:
                            assert 0.0 <= lo <= hi <= 360.0
                    for excl in doc.get("exclusions", ()):
                        if "spells" in excl:
                            excluded_spells.update(excl["spells"])
                        if "ui_elements" in excl:
                            assert "ui_dialog" in excl["ui_elements"]
                            assert "font_atlas" in excl["ui_elements"]

                assert seen_rules == EXPECTED_BRIGHTMAP_RULES
                assert EXPECTED_EXCLUDED_SPELLS <= excluded_spells

                mapping = tomllib.loads(pack.read("mapping.toml").decode())
                assert mapping["schema"] == 1
                assert "atmosphere_pack" not in mapping
                assert mapping["brightmaps_index"] == "brightmaps.toml"
                assert mapping["ui_isolation"]["max_emissive_bleed"] == 0.0
                assert mapping["hdr_budgets"]["ui_max"] == 0.0
                assert set(mapping["companions"]["emissive_suffixes"]) == {
                    "_e.png",
                    "_brightmap.png",
                }
                for area in mapping["areas"]:
                    assert area["atmosphere_preset"] in EXPECTED_ATMOSPHERE_PRESETS
                    assert "atmosphere_file" not in area
                    assert set(area["brightmap_rules"]) <= seen_rules
                    assert 0.0 <= area["shadow_strength"] <= 1.0
                    assert 0.0 <= area["shadow_softness"] <= 1.0
                    assert 0.0 <= area["reflection_strength"] <= 1.0
                    assert 0.0 <= area["reflection_ripple"] <= 1.0
                    assert all(HEX_RGB_RE.match(c) for c in area["emitter_colors"])
                assert {
                    z["id"] for z in mapping["reflection_zones"]
                } == EXPECTED_REFLECTION_ZONES
                for zone in mapping["reflection_zones"]:
                    assert 0.0 <= zone["reflection_strength"] <= 1.0
                    assert 0.0 <= zone["reflection_ripple"] <= 1.0
                assert {
                    wp["id"] for wp in mapping["weather_particles"]
                } == EXPECTED_WEATHER_PARTICLES
                for wp in mapping["weather_particles"]:
                    assert HEX_RGB_RE.match(wp["color_rgb"])
                    assert wp["rate"] >= 0.0
                assert {
                    cat["id"] for cat in mapping["categories"]
                } == EXPECTED_BRIGHTMAP_RULE_FILES
                for cat in mapping["categories"]:
                    assert cat["rule_file"] in names
                    assert set(cat["atmosphere_presets"]) <= EXPECTED_ATMOSPHERE_PRESETS
                    assert set(cat["companion_maps"]) == {
                        "_e.png",
                        "_n.png",
                        "_orm.png",
                    }
                    rules = tomllib.loads(pack.read(cat["rule_file"]).decode())["rules"]
                    if cat["id"] == "hud-ui-and-icons":
                        assert cat["hdr_gain_budget"] == 0.0
                        assert all(rule["gain"] == 0.0 for rule in rules)
                    elif cat["id"] == "chrysm-crystals":
                        assert 0.0 < cat["hdr_gain_budget"] <= 0.72
                        assert all(0.0 < rule["gain"] <= 0.72 for rule in rules)
                        assert all(
                            rule["profile"] == "hue_locked_crystal"
                            and all(
                                lo >= 250.0 and hi <= 320.0
                                for lo, hi in rule["hue_ranges"]
                            )
                            for rule in rules
                        )
                    else:
                        assert cat["hdr_gain_budget"] > 0.0
            elif manifest["category"] == "ui":
                assert manifest["default_enabled"] is True
                assert manifest["ui_layout"] == "hud_layout.toml"
                assert manifest["theme"] == "theme.toml"
                layout = tomllib.loads(pack.read("hud_layout.toml").decode())
                assert set(layout) == {"schema", "defaults", "profiles"}
                assert layout["schema"] == 1
                assert set(layout["profiles"]) == EXPECTED_WIDESCREEN_PROFILES
                for skin_path in EXPECTED_WIDESCREEN_SKINS:
                    assert skin_path in names
                    assert pack.read(skin_path).startswith(b"\x89PNG\r\n\x1a\n")
                theme = tomllib.loads(pack.read("theme.toml").decode())
                assert set(theme) == {"schema", "ui", "tokens", "tones", "textures"}
                assert theme["schema"] == 1
                ui = theme["ui"]
                assert set(ui) == EXPECTED_THEME_UI_KEYS
                assert ui["style"] == "modern"
                for field in EXPECTED_THEME_UI_KEYS - {"style"}:
                    assert type(ui[field]) is int and 0 <= ui[field] <= 0xFFFFFF
                textures = theme["textures"]
                assert textures["panel"]["sprite"] == "assets/ui/panel_9slice.png"
                assert textures["card"]["sprite"] == "assets/ui/dialog_frame_9slice.png"
                assert textures["button"]["sprite"] == "assets/ui/gauge_bar_9slice.png"
                assert textures["banner"] == "assets/ui/safe_vignette.png"
            else:
                raise AssertionError(
                    f"Unsupported data pack category: {manifest['category']}"
                )

    luau_check = subprocess.run(
        [
            sys.executable,
            str(ROOT / "tools" / "check_luau.py"),
            "--allow-missing-tools",
        ],
        cwd=ROOT,
        check=False,
    )
    assert luau_check.returncode == 0, "tools/check_luau.py failed"


if __name__ == "__main__":
    target = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "dist"
    main(target)
