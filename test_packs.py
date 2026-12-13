"""Exercise the seed boundaries, dialogue and generated scripts in release packs."""

import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
import zipfile
from pathlib import Path

from build import (
    BUNDLE_DIR,
    BUNDLE_FILE,
    DEFAULT_EMBER,
    DESCRIPTIONS,
    EMBLEM,
    EMBLEM_THEMES,
    ENTRY_PATHS,
    FONT_LOCALES,
    LOCALE_NAMES,
    LOCALES,
    LOCALIZATION,
    LOCALIZATION_FONT,
    LOCALIZATION_FONT_LICENSE,
    MAX_SCRIPT_BYTES,
    PACKS,
    PLUGIN,
    PROFILE,
    PROFILES,
    ROOT,
    SCRIPT,
    THEME,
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


def check_bonus(script: str, *, pacts: bool = True) -> None:
    assert script.startswith("--!strict\n") and len(script.encode()) <= 8192
    cases = (
        "local pacts = "
        + str(pacts).lower()
        + """
assert(type(bonus) == "function")
type Win = {
    seed: number, area: number, battle_count: number, turns: number,
    wounded: number, fallen: number,
}
local rewards = {{8, 4}, {5, 8}, {6, 6}, {9, 5}, {4, 12}, {7, 10}}
local function check(win: Win, index: number)
    local turns, wounded, fallen = win.turns, win.wounded, win.fallen
    local goals = {
        turns == 1 or turns == 2, fallen == 0, wounded > 0,
        turns >= 3 and turns <= 5, wounded + fallen == 0, turns >= 4,
    }
    local last = wounded > 0 and fallen == 0
    local earned = if pacts and goals[index] then rewards[index] else {0, 0}
    local exp, cash = bonus(win)
    assert(exp == earned[1] + (if last then wounded * 5 else 0))
    assert(cash == earned[2] + (if last then 3 else 0))
    local again, coins = bonus(win)
    assert(again == exp and coins == cash)
end
for wounded = 0, 3 do
    for fallen = 0, 3 - wounded do
        for turns = 0, 6 do
            for index = 1, 6 do
                check({seed=42, area=6, battle_count=index+5, turns=turns,
                       wounded=wounded, fallen=fallen}, index)
            end
        end
    end
end
check({seed=43, area=6, battle_count=6, turns=7, wounded=1, fallen=0}, 2)
check({seed=42, area=7, battle_count=6, turns=7, wounded=1, fallen=0}, 6)
check({seed=2147483647, area=255, battle_count=4294967295, turns=4, wounded=1, fallen=0}, 2)
"""
    )
    with tempfile.TemporaryDirectory() as folder:
        source = Path(folder) / "bonus.luau"
        body = script.removeprefix("--!strict\n")
        harness = f"--!strict\nlocal bonus = (function()\n{body}\nend)()\n{cases}"
        source.write_text(harness, encoding="utf-8")
        subprocess.run([ANALYZER, "--mode=strict", source], check=True)
        subprocess.run([LUAU, source], check=True)


def check_scout(config: dict) -> None:
    assert set(config) == {"young", "adult"}
    for age in config.values():
        assert set(age) == {"scout", "critical", "fallen"}
        for line in age.values():
            assert 1 <= len(line) <= 42 and line.isascii() and line.isprintable()
    assert config["young"] != config["adult"]


def check_theme(data: bytes, key: str) -> None:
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
    expected = {"style", *colors}
    if key in EMBLEM_THEMES:
        expected.add("emblem")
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
    return BUNDLE_FILE if key == "languages" else f"bof3-{key}.pk4"


assert {path.name for path in output.glob("*.pk4")} == {
    pack_filename(key) for key in PACKS
}
for key, (name, kind) in PACKS.items():
    root = ROOT / (
        "themes" if kind == "theme" else "ember-hd" if key in VARIANTS else key
    )
    if kind == "languages":
        root = ROOT / "locales"
    profiles = PROFILES.get(key, ())
    entry = ENTRY_PATHS.get(kind)
    with zipfile.ZipFile(output / pack_filename(key)) as pack:
        assert pack.testzip() is None
        for path in pack.namelist():
            validate_entry(path)
        manifest = tomllib.loads(pack.read("mod.toml").decode())
        assert re.fullmatch(r"[a-z0-9]+(?:-[a-z0-9]+)*", key)
        has_emblem = key in EMBLEM_THEMES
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
        else:
            expected_manifest[kind] = entry
        if has_emblem:
            expected_manifest["emblem"] = EMBLEM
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
            for locale_key in sorted(LOCALES):
                locale = LOCALES[locale_key]
                code = locale.lower()
                source = ROOT / "locales" / locale
                catalog_path = f"{BUNDLE_DIR}/{code}.toml"
                expected.add(catalog_path)
                assert pack.read(catalog_path) == (source / LOCALIZATION).read_bytes()
                if locale in FONT_LOCALES:
                    for bundled, original in (
                        (f"{BUNDLE_DIR}/{code}.hex", LOCALIZATION_FONT),
                        (
                            f"{BUNDLE_DIR}/{code}-font-license.txt",
                            LOCALIZATION_FONT_LICENSE,
                        ),
                    ):
                        expected.add(bundled)
                        assert pack.read(bundled) == (source / original).read_bytes()
        if kind == "script":
            source = pack.read(PLUGIN)
            assert source == (root / PLUGIN).read_bytes()
            assert (
                source.startswith(b"--!strict\n")
                and len(source) <= MAX_SCRIPT_BYTES
                and b"\0" not in source
            )
        if kind == "theme":
            expected.add(SCRIPT)
            data = pack.read(THEME)
            assert data == (root / f"{key}.toml").read_text(encoding="utf-8").encode()
            if has_emblem:
                expected.add(EMBLEM)
                pixels = pack.read(EMBLEM)
                asset = root / Path(EMBLEM).parent / f"{key}.txt"
                assert (
                    pixels
                    == asset.read_text(encoding="ascii").removesuffix("\n").encode()
                )
                data += b'emblem = "' + pixels + b'"\n'
            check_theme(data, key)
        if key in VARIANTS:
            expected.add(SCRIPT)
            assert (
                pack.read(PROFILE)
                == (root / f"{VARIANTS[key]}.toml")
                .read_text(encoding="utf-8")
                .encode()
                .split(b"[audio]", 1)[0]
            )
        elif kind == "profile":
            assert pack.read(PROFILE) == pack.read(DEFAULT_EMBER)
        if SCRIPT in expected:
            assert pack.read(SCRIPT) == (root / SCRIPT).read_bytes()
        assert pack.namelist() == sorted(expected)
        assert pack.read("README.md") == (root / "README.md").read_bytes()
        for profile in profiles:
            config = tomllib.loads(pack.read(f"{profile}.toml").decode())
            assert ("expedition" in config) == (key == "nightfall")
            if key == "teepo":
                check_scout(config)
                continue
            assert config["video"]["display_effect"] == (
                "cool_shadows"
                if key == "nightfall" or profile == "prism"
                else "off"
                if profile == "light"
                else "selective_glow"
            )
            assert ("glow" in config) == (profile in {"aurora", "hd"})
            if profile == "hd":
                assert config["glow"]["colors"] == [0xFFE593, 0xFF8531, 0x7BEFFF]
            if key == "ember-hd" and profile != "light":
                video = config["video"]
                assert video["widescreen"] == "auto"
                assert video["motion_interpolation"] == (profile != "comfort")
                assert video["texture_policy"] == (
                    "polys_only" if profile == "prism" else "all"
                )
            if profile == "prism":
                assert config["video"]["present_shader"] == "cas"
            if profile == "aurora":
                assert config["video"]["display_effect"] == "selective_glow"
                assert config["glow"]["colors"] == [0xC073FF, 0xFFE593]
            if key == "nightfall":
                run = config["expedition"]
                assert run["combat"] is True and run["hunt"] is True
                assert 1 <= run["soul"] <= 3 and 1 <= run["weapon"] <= 3
                if profile != "eclipse":
                    assert run["soul"] == run["weapon"] == run["path"] + 1
                hints = run["story_hints"]
                assert len(hints) == 6
                titles = (
                    "Swift Fang",
                    "Hold Fast",
                    "Red Thread",
                    "Third Bell",
                    "Dawn Guard",
                    "Long Watch",
                )
                for hint, title in zip(hints, titles, strict=True):
                    assert hint.startswith(title) and len(hint) <= 42
                    assert hint.isascii() and hint.isprintable()
                check_bonus(run["victory_script"])

command = [LUAU, ROOT / "nightfall" / SCRIPT, "-a", "eclipse"]
last = subprocess.check_output([*command, "42", "1", "last-light"], text=True)
run = tomllib.loads(last)["expedition"]
assert "story_hints" not in run
check_bonus(run["victory_script"], pacts=False)
drafts = set()
gear = set()
for seed in (*range(1, 21), 2147483647):
    args = [*command, str(seed)]
    profile = subprocess.check_output(args, text=True)
    assert profile == subprocess.check_output(args, text=True)
    run = tomllib.loads(profile)["expedition"]
    assert run["seed"] == seed and 0 <= run["path"] <= 2 and 1 <= run["charm"] <= 3
    assert 1 <= run["soul"] <= 3 and 1 <= run["weapon"] <= 3
    drafts.add((run["path"], run["charm"]))
    gear.add((run["soul"], run["weapon"]))
assert len(drafts) >= 5 and len(gear) >= 5
for invalid in ("0", "-1", "2.5", "2147483648", "oops"):
    assert (
        subprocess.run([*command, invalid], check=False, capture_output=True).returncode
        != 0
    )

palette = [LUAU, ROOT / "ember-hd" / SCRIPT, "-a", "aurora"]
for size in range(1, 5):
    colors = ["30D5C8", "ffbf00", "000001", "ffffff"][:size]
    result = subprocess.check_output([*palette, *colors], text=True)
    assert tomllib.loads(result)["glow"]["colors"] == [
        int(color, 16) for color in colors
    ]
for invalid in (["bad"], ["12XYZ3"], ["FFFFFF"] * 5):
    result = subprocess.run([*palette, *invalid], check=False, capture_output=True)
    assert result.returncode and not result.stdout

theme_generator = [LUAU, ROOT / "themes" / SCRIPT, "-a"]
for invalid in ([], ["unknown"], ["lagoon", "extra"], ["christmas", "4" * 256]):
    result = subprocess.run(
        [*theme_generator, *invalid], check=False, capture_output=True
    )
    assert result.returncode and not result.stdout
for key in sorted(EMBLEM_THEMES):
    pixels = (
        (ROOT / "themes" / Path(EMBLEM).parent / f"{key}.txt")
        .read_text(encoding="ascii")
        .removesuffix("\n")
    )
    inline_theme = subprocess.check_output([*theme_generator, key, pixels], text=True)
    assert tomllib.loads(inline_theme)["ui"]["emblem"] == pixels
