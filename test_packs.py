"""Exercise the generated profiles, themes and scripts in release packs."""

import re
import shutil
import subprocess
import sys
import tomllib
import zipfile
from pathlib import Path

from build import (
    BUNDLE_DIR,
    BUNDLE_FILES,
    DEFAULT_EMBER,
    DESCRIPTIONS,
    ENTRY_PATHS,
    FONT_LOCALES,
    LOCALE_NAMES,
    LOCALES,
    MAX_SCRIPT_BYTES,
    PACKS,
    PLUGIN,
    PROFILE,
    PROFILES,
    ROOT,
    SCRIPT,
    THEME_BUNDLE_DIR,
    THEMES,
    VARIANTS,
    validate_entry,
)


def find_luau() -> tuple[Path, str]:
    command = shutil.which(sys.argv[1])
    if command is None:
        raise ValueError(f"Luau interpreter not found: {sys.argv[1]}")
    interpreter = Path(command).absolute()
    analyzer = shutil.which(str(interpreter.with_name("luau-analyze"))) or shutil.which(
        "luau-analyze"
    )
    if analyzer is None:
        raise ValueError("luau-analyze is required to verify the packs")
    return interpreter, analyzer


LUAU, ANALYZER = find_luau()


def check_sources() -> None:
    tests = sorted({*ROOT.glob("*/test_plugin.luau"), *ROOT.glob("*/tests/**/*.luau")})
    sources = sorted(
        {
            *ROOT.glob("*/scripts/**/*.luau"),
            *ROOT.glob("tests/**/*.luau"),
            *ROOT.glob("sdk/**/*.luau"),
            *tests,
        }
    )
    for source in sources:
        assert source.read_bytes().startswith(b"--!strict\n"), source
    subprocess.run([ANALYZER, "--mode=strict", *sources], check=True)
    subprocess.run([LUAU, ROOT / "sdk/check.luau"], check=True)
    for test in tests:
        subprocess.run([LUAU, test], check=True)


def check_archive_layout() -> None:
    for path in (
        "preview.png",
        "plugin.luau",
        "assets/plugin.Luau",
        "scripts/preview.png",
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


check_sources()
check_archive_layout()
output = Path(sys.argv[2]) if len(sys.argv) > 2 else ROOT / "dist"
def pack_filename(key: str) -> str:
    return BUNDLE_FILES.get(key, f"bof3-{key}.pk4")


assert {path.name for path in output.glob("*.pk4")} == {
    pack_filename(key) for key in PACKS
}
for key, (name, kind) in PACKS.items():
    root = ROOT / key
    if kind == "languages":
        root = ROOT / "locales"
    elif kind == "themes":
        root = ROOT / "themes"
    elif key in VARIANTS:
        root = ROOT / "ember-hd"
    profiles = PROFILES.get(key, ())
    entry = ENTRY_PATHS.get(kind)
    with zipfile.ZipFile(output / pack_filename(key)) as pack:
        assert pack.testzip() is None
        for path in pack.namelist():
            validate_entry(path)
        manifest = tomllib.loads(pack.read("mod.toml").decode())
        assert re.fullmatch(r"[a-z0-9]+(?:-[a-z0-9]+)*", key)
        expected_manifest = {
            "api_version": 1,
            "id": key,
            "name": name,
            "description": DESCRIPTIONS[key],
        }
        if kind == "languages":
            expected_manifest["languages"] = [
                {
                    "id": locale_key,
                    "name": LOCALE_NAMES[locale_key],
                    **({"font": True} if LOCALES[locale_key] in FONT_LOCALES else {}),
                }
                for locale_key in sorted(LOCALES)
            ]
        elif kind == "themes":
            expected_manifest["themes"] = [
                {"id": theme_id, "name": THEMES[theme_id], "emblem": True}
                for theme_id in sorted(THEMES)
            ]
        else:
            expected_manifest[kind] = entry
        assert manifest == expected_manifest
        assert 0 < len(manifest["description"].encode()) <= 128
        assert type(manifest["api_version"]) is int

        expected = {"mod.toml", "README.md"} | ({entry} if entry else set())
        if profiles:
            expected.update(
                {SCRIPT, "metadata.toml", *(f"{name}.toml" for name in profiles)}
            )
            assert pack.read("metadata.toml") == (root / "mod.toml").read_bytes()
        if kind == "languages":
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
        if kind == "script":
            source = pack.read(PLUGIN)
            assert source == (root / PLUGIN).read_bytes()
            assert (
                source.startswith(b"--!strict\n")
                and len(source) <= MAX_SCRIPT_BYTES
                and b"\0" not in source
            )
        if kind == "themes":
            for theme_id in sorted(THEMES):
                expected.update(
                    (
                        f"{THEME_BUNDLE_DIR}/{theme_id}.toml",
                        f"{THEME_BUNDLE_DIR}/{theme_id}.txt",
                    )
                )
                data = pack.read(f"{THEME_BUNDLE_DIR}/{theme_id}.toml")
                assert data == (root / f"{theme_id}.toml").read_text(
                    encoding="utf-8"
                ).encode()
                pixels = pack.read(f"{THEME_BUNDLE_DIR}/{theme_id}.txt")
                asset = root / "assets" / "ui" / f"{theme_id}.txt"
                assert (
                    pixels
                    == asset.read_text(encoding="ascii").removesuffix("\n").encode()
                )
                check_theme(data + b'emblem = "' + pixels + b'"\n')
        if key in VARIANTS:
            expected.add(SCRIPT)
            assert (
                pack.read(PROFILE)
                == (root / f"{VARIANTS[key]}.toml").read_text(encoding="utf-8").encode()
            )
        elif kind == "profile":
            assert pack.read(PROFILE) == pack.read(DEFAULT_EMBER)
        if SCRIPT in expected:
            assert pack.read(SCRIPT) == (root / SCRIPT).read_bytes()
        assert pack.namelist() == sorted(expected)
        assert pack.read("README.md") == (root / "README.md").read_bytes()
        for profile in profiles:
            config = tomllib.loads(pack.read(f"{profile}.toml").decode())
            assert config["video"]["display_effect"] == (
                "cool_shadows"
                if profile == "prism"
                else "off"
                if profile == "light"
                else "selective_glow"
            )
            assert ("glow" in config) == (profile == "hd")
            if profile == "hd":
                assert config["glow"]["colors"] == [0xFFE593, 0xFF8531, 0x7BEFFF]
            if key == "ember-hd" and profile != "light":
                video = config["video"]
                assert video["widescreen"] == "auto"
                assert video["motion_interpolation"] is True
                assert video["texture_policy"] == (
                    "polys_only" if profile == "prism" else "all"
                )
            if profile == "prism":
                assert config["video"]["present_shader"] == "cas"


theme_generator = [LUAU, ROOT / "themes" / SCRIPT, "-a"]
for invalid in ([], ["unknown"], ["lagoon", "extra"], ["christmas", "4" * 256]):
    result = subprocess.run(
        [*theme_generator, *invalid], check=False, capture_output=True
    )
    assert result.returncode and not result.stdout
for key in sorted(THEMES):
    pixels = (
        (ROOT / "themes" / "assets" / "ui" / f"{key}.txt")
        .read_text(encoding="ascii")
        .removesuffix("\n")
    )
    inline_theme = subprocess.check_output([*theme_generator, key, pixels], text=True)
    assert tomllib.loads(inline_theme)["ui"]["emblem"] == pixels
