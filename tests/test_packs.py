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
    SCRIPT_PACKS,
    validate_data_entry,
    validate_entry,
    validate_script_entry,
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
    }
    pack_dirs = {p.name for p in (ROOT / "packs").iterdir() if p.is_dir()}
    assert pack_dirs == set(SCRIPT_PACKS) | set(DATA_PACKS)
    assert RETIRED_PACKS.isdisjoint(set(PACKS) | set(SCRIPT_PACKS) | set(DATA_PACKS))
    assert RETIRED_PACKS.isdisjoint(pack_dirs)
    expected_pk4s = (
        {filename for _, filename in PACKS.values()}
        | {f"{key}.pk4" for key in SCRIPT_PACKS}
        | {f"{key}.pk4" for key in DATA_PACKS}
    )
    assert len(expected_pk4s) == 6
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

    ALLOWED_CAPABILITIES = {
        "party.write",
        "battle.write",
        "wallet.write",
        "inventory.write",
        "text.read",
        "text.write",
        "data.write",
    }
    ALLOWED_SCRIPT_KEYS = {
        "schema",
        "scripts",
        "api_version",
        "api",
        "id",
        "name",
        "description",
        "version",
        "author",
        "category",
        "capabilities",
        "dependencies",
        "internals",
        "settings",
    }
    VERIFIED_EVENTS = {
        "battle.before",
        "battle.start",
        "battle.round_start",
        "battle.round_end",
        "battle.turn_start",
        "battle.turn_end",
        "battle.ability_use",
        "battle.form_change",
        "battle.enemy_spawn",
        "battle.enemies_ready",
        "battle.enemy_defeated",
        "battle.end",
        "field.step",
        "field.area_enter",
        "field.area_leave",
        "field.world_map_enter",
        "field.chest_open",
        "minigame.fishing_catch",
        "game.new_game",
        "game.loaded",
        "game.saved",
        "party.skill_learned",
        "party.rest",
        "frame",
        "input",
        "shop.open",
        "settings.change",
        "menu.action",
    }
    VERIFIED_FILTERS = {
        "reward.exp",
        "reward.zenny",
        "reward.item_count",
        "battle.damage",
        "battle.drop_chance",
        "battle.steal_chance",
        "battle.learn_chance",
        "battle.escape_chance",
        "battle.hit_chance",
        "battle.crit_chance",
        "battle.dragon_ap_cost",
        "battle.preemptive_turn",
        "battle.status_recovery",
        "party.ap_cost",
        "party.level_up",
        "party.master_levels",
        "party.master_teach_again",
        "party.equipment_regen",
        "field.encounter",
        "field.walk_speed",
        "field.desert_water",
        "field.floor_damage",
        "shop.price_buy",
        "shop.price_sell",
        "minigame.fishing_lure_keep",
        "minigame.fishing_tension",
        "menu.can_camp",
    }
    VERIFIED_CAPS = {
        "hp",
        "ap",
        "stat",
        "damage",
        "stack",
        "zenny",
        "exp",
        "level",
        "enemy_level",
    }

    def check_settings(settings: list[dict]) -> None:
        seen_keys: set[str] = set()
        common_optional = {"help", "parent", "visible_when", "enabled_when"}
        for row in settings:
            assert isinstance(row, dict)
            key = row["key"]
            assert isinstance(key, str) and re.fullmatch(r"[a-z0-9_]{1,64}", key)
            assert key not in seen_keys
            seen_keys.add(key)
            assert (
                isinstance(row["label"], str) and 0 < len(row["label"].encode()) <= 256
            )
            if "help" in row:
                assert (
                    isinstance(row["help"], str)
                    and 0 < len(row["help"].encode()) <= 1024
                )
            kind = row["type"]
            extra = set(row) - {"key", "label", "type"} - common_optional
            if kind in ("toggle", "bool"):
                assert extra == {"default"} and type(row["default"]) is bool
            elif kind in ("slider", "int"):
                assert (
                    {"default", "min", "max"}
                    <= extra
                    <= {
                        "default",
                        "min",
                        "max",
                        "step",
                        "unit",
                    }
                )
                assert type(row["default"]) is int
                assert type(row["min"]) is int and type(row["max"]) is int
                assert row["min"] <= row["default"] <= row["max"]
                step = row.get("step", 1)
                assert type(step) is int and step >= 1
                if "unit" in row:
                    assert (
                        isinstance(row["unit"], str)
                        and 0 < len(row["unit"].encode()) <= 64
                    )
            elif kind in ("choice", "enum"):
                opt_key = "options" if "options" in extra else "choices"
                assert {opt_key, "default"} <= extra <= {opt_key, "default", "labels"}
                options = row[opt_key]
                assert isinstance(options, list) and options
                assert all(isinstance(o, str) and o for o in options)
                assert len(set(options)) == len(options)
                assert row["default"] in options
                if "labels" in row:
                    labels = row["labels"]
                    assert isinstance(labels, list) and len(labels) == len(options)
                    assert all(isinstance(lbl, str) and lbl for lbl in labels)
                    assert len(set(labels)) == len(labels)
            else:
                raise AssertionError(f"Unsupported setting type: {kind}")

    for key in SCRIPT_PACKS:
        with zipfile.ZipFile(output / f"{key}.pk4") as pack:
            assert pack.testzip() is None
            names = pack.namelist()
            for path in names:
                validate_script_entry(path)
            assert "mod.toml" in names and "scripts/control.luau" in names
            manifest = tomllib.loads(pack.read("mod.toml").decode())
            assert set(manifest) <= ALLOWED_SCRIPT_KEYS
            assert manifest["schema"] == 1 and manifest["scripts"] is True
            assert manifest["id"] == key
            assert isinstance(manifest["name"], str) and manifest["name"]
            assert isinstance(manifest["version"], str) and manifest["version"]
            assert isinstance(manifest["author"], str) and manifest["author"]
            assert 0 < len(manifest["description"].encode()) <= 128
            caps = manifest.get("capabilities", [])
            assert isinstance(caps, list) and set(caps) <= ALLOWED_CAPABILITIES
            if "settings" in manifest:
                assert isinstance(manifest["settings"], list)
                check_settings(manifest["settings"])
            script = pack.read("scripts/control.luau").decode()
            assert "mods.on(" in script or "mods.filter(" in script
            assert "api_version" not in script and "plugin.luau" not in script
            for event in re.findall(r'mods\.on\(\s*"([^"]+)"', script):
                assert event in VERIFIED_EVENTS, f"{key}: unverified event {event}"
            for flt in re.findall(r'mods\.filter\(\s*"([^"]+)"', script):
                assert flt in VERIFIED_FILTERS, f"{key}: unverified filter {flt}"
            for cap in re.findall(r'mods\.cap\(\s*"([^"]+)"', script):
                assert cap in VERIFIED_CAPS, f"{key}: unverified cap {cap}"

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
    EXPECTED_WIDESCREEN_PROFILES = {"16:10", "16:9", "18:9", "21:9", "32:9"}
    EXPECTED_WIDESCREEN_SKINS = {
        "assets/ui/panel_9slice.png",
        "assets/ui/dialog_frame_9slice.png",
        "assets/ui/gauge_bar_9slice.png",
        "assets/ui/cursor_accent.png",
        "assets/ui/safe_vignette.png",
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
                    assert cat["hdr_gain_budget"] > 0.0
            elif manifest["category"] == "ui":
                assert manifest["default_enabled"] is True
                assert manifest["ui_layout"] == "hud_layout.toml"
                assert manifest["theme"] == "theme.toml"
                layout = tomllib.loads(pack.read("hud_layout.toml").decode())
                assert layout["schema"] == 1
                assert layout["scaling"] == "hor_plus"
                assert layout["hor_plus"]["enabled"] is True
                assert layout["hor_plus"]["mode"] == "continuous"
                assert layout["ui_isolation"]["max_emissive_bleed"] == 0.0
                assert {
                    p["id"] for p in layout["profiles"]
                } == EXPECTED_WIDESCREEN_PROFILES
                skin_paths = {v for v in layout["skins"].values() if isinstance(v, str)}
                assert skin_paths >= EXPECTED_WIDESCREEN_SKINS
                for skin_path in EXPECTED_WIDESCREEN_SKINS:
                    assert skin_path in names
                    assert pack.read(skin_path).startswith(b"\x89PNG\r\n\x1a\n")
                theme = tomllib.loads(pack.read("theme.toml").decode())
                assert theme["schema"] == 1
                for field in ("surface", "border", "accent", "text"):
                    assert HEX_RGB_RE.match(theme["palette"][field])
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
