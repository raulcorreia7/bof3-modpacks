"""Check the archive layout, bundle manifests and themes in the release packs."""

import re
import sys
import tomllib
import zipfile
from pathlib import Path

from build import (
    BUNDLE_DIR,
    DESCRIPTIONS,
    FONT_LOCALES,
    LOCALE_NAMES,
    LOCALES,
    PACKS,
    ROOT,
    SCRIPT_PACKS,
    THEME_BUNDLE_DIR,
    THEMES,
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


def check_theme(data: bytes) -> None:
    config = tomllib.loads(data.decode())
    assert set(config) == {"ui"}
    theme = config["ui"]
    colors = {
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
    expected = {"style", *colors, "emblem"}
    emblem = theme["emblem"]
    assert re.fullmatch(r"[0-3]{256}", emblem)
    assert set(emblem) == {"0", "1", "2", "3"}
    assert set(theme) == expected and theme["style"] == "modern"
    for role in colors:
        color = theme[role]
        assert type(color) is int and 0 <= color <= 0xFFFFFF


check_archive_layout()
output = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "dist"
expected_pk4s = {filename for _, filename in PACKS.values()} | {
    f"{key}.pk4" for key in SCRIPT_PACKS
}
assert {path.name for path in output.glob("*.pk4")} == expected_pk4s
for key, (name, filename) in PACKS.items():
    root = ROOT / ("locales" if key == "languages" else "themes")
    with zipfile.ZipFile(output / filename) as pack:
        assert pack.testzip() is None
        for path in pack.namelist():
            validate_entry(path)
        manifest = tomllib.loads(pack.read("mod.toml").decode())
        expected_manifest = {
            "api_version": 1,
            "id": key,
            "name": name,
            "description": DESCRIPTIONS[key],
        }
        if key == "languages":
            expected_manifest["languages"] = [
                {
                    "id": locale_key,
                    "name": LOCALE_NAMES[locale_key],
                    **({"font": True} if LOCALES[locale_key] in FONT_LOCALES else {}),
                }
                for locale_key in sorted(LOCALES)
            ]
        else:
            expected_manifest["themes"] = [
                {"id": theme_id, "name": THEMES[theme_id], "emblem": True}
                for theme_id in sorted(THEMES)
            ]
        assert manifest == expected_manifest
        assert 0 < len(manifest["description"].encode()) <= 128
        assert type(manifest["api_version"]) is int

        expected = {"mod.toml", "README.md"}
        if key == "languages":
            # Entry set only; source bytes and glyphs are checked in test_locales.py.
            for locale in LOCALES.values():
                code = locale.lower()
                expected.add(f"{BUNDLE_DIR}/{code}.toml")
                if locale in FONT_LOCALES:
                    expected.update(
                        (
                            f"{BUNDLE_DIR}/{code}.hex",
                            f"{BUNDLE_DIR}/{code}-font-license.txt",
                        )
                    )
        else:
            for theme_id in sorted(THEMES):
                expected.update(
                    (
                        f"{THEME_BUNDLE_DIR}/{theme_id}.toml",
                        f"{THEME_BUNDLE_DIR}/{theme_id}.txt",
                    )
                )
                data = pack.read(f"{THEME_BUNDLE_DIR}/{theme_id}.toml")
                assert data == (root / f"{theme_id}.toml").read_bytes()
                pixels = pack.read(f"{THEME_BUNDLE_DIR}/{theme_id}.txt")
                asset = root / "assets" / "ui" / f"{theme_id}.txt"
                assert (
                    pixels
                    == asset.read_text(encoding="ascii").removesuffix("\n").encode()
                )
                check_theme(data + b'emblem = "' + pixels + b'"\n')
        assert pack.namelist() == sorted(expected)
        assert pack.read("README.md") == (root / "README.md").read_bytes()

ALLOWED_CAPABILITIES = {
    "party.write",
    "battle.write",
    "wallet.write",
    "inventory.write",
    "text.read",
}
ALLOWED_SCRIPT_KEYS = {
    "api_version",
    "api",
    "id",
    "name",
    "description",
    "version",
    "author",
    "capabilities",
    "dependencies",
    "internals",
    "settings",
}
for key in SCRIPT_PACKS:
    with zipfile.ZipFile(output / f"{key}.pk4") as pack:
        assert pack.testzip() is None
        names = pack.namelist()
        for path in names:
            validate_script_entry(path)
        assert "mod.toml" in names and "scripts/control.luau" in names
        manifest = tomllib.loads(pack.read("mod.toml").decode())
        assert set(manifest) <= ALLOWED_SCRIPT_KEYS
        assert manifest["api_version"] == 1 and manifest["api"] == 1
        assert manifest["id"] == key
        assert isinstance(manifest["name"], str) and manifest["name"]
        assert isinstance(manifest["version"], str) and manifest["version"]
        assert isinstance(manifest["author"], str) and manifest["author"]
        assert 0 < len(manifest["description"].encode()) <= 128
        caps = manifest.get("capabilities", [])
        assert isinstance(caps, list) and set(caps) <= ALLOWED_CAPABILITIES
        script = pack.read("scripts/control.luau").decode()
        assert "mods.on(" in script or "mods.filter(" in script
        assert "api_version" not in script and "plugin.luau" not in script
