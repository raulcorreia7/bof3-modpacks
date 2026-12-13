"""Build Enhanced packs from reviewed sources and check every generated profile."""

import argparse
import subprocess
import tomllib
import zipfile
from pathlib import Path, PurePosixPath

ROOT = Path(__file__).resolve().parent
SCRIPT = "scripts/main.luau"
PLUGIN = "scripts/plugin.luau"
MAX_SCRIPT_BYTES = 12 * 1024
THEME_BUNDLE_DIR = "assets/themes"
THEME_BUNDLE_FILE = "themes.pk4"
THEMES = {
    "lagoon": "Lagoon",
    "solstice": "Solstice",
    "orchid": "Orchid",
    "christmas": "Christmas",
    "30th-anniversary": "30th Anniversary",
    "black-lantern": "Black Lantern",
}
PROFILE = "profile.toml"
LOCALIZATION = "assets/localization.toml"
LOCALIZATION_FONT = "assets/localization.hex"
LOCALIZATION_FONT_LICENSE = "assets/FONT-LICENSE.txt"
BUNDLE_DIR = "assets/localizations"
BUNDLE_FILE = "languages.pk4"
LOCALES = {
    "locale-en": "en",
    "locale-pt-pt": "pt-PT",
    "locale-pt-br": "pt-BR",
    "locale-de-de": "de-DE",
    "locale-fr-fr": "fr-FR",
    "locale-it-it": "it-IT",
    "locale-es-es": "es-ES",
    "locale-ru-ru": "ru-RU",
    "locale-pl-pl": "pl-PL",
    "locale-ja-jp": "ja-JP",
    "locale-zh-cn": "zh-CN",
    "locale-zh-tw": "zh-TW",
    "locale-ko-kr": "ko-KR",
}
FONT_LOCALES = {"ja-JP", "zh-CN", "zh-TW", "ko-KR", "ru-RU", "pl-PL"}
DEFAULT_EMBER = "light.toml"
VARIANTS = {
    "ember-prism": "prism",
    "ember-sharp": "hd",
}

PROFILES = {
    "ember-hd": ("hd", "light", "prism"),
}

# Each archive publishes one selectable entry point. Older files remain available by path.
# Language names use Latin script so they can be read before the pack's font is active.
# The 13 catalogs ship as one "languages" bundle; entry IDs stay locale-*
# so saved language choices and system-locale matching are unchanged. The six
# overlay themes ship as one "themes" bundle the same way; entry IDs stay the
# former pack IDs, so saved theme choices are unchanged.
LOCALE_NAMES = {
    "locale-en": "English Reference",
    "locale-pt-pt": "PT Portugal",
    "locale-pt-br": "PT Brasil",
    "locale-de-de": "Deutsch",
    "locale-fr-fr": "Français",
    "locale-it-it": "Italiano (Italia)",
    "locale-es-es": "Español",
    "locale-ru-ru": "Russkiy (Russia)",
    "locale-pl-pl": "Polski (Polska)",
    "locale-ja-jp": "Nihongo (Japan)",
    "locale-zh-cn": "Zhongwen (Hans)",
    "locale-zh-tw": "Zhongwen (Hant)",
    "locale-ko-kr": "Hangugeo",
}
PACKS = {
    "languages": ("Languages", "languages"),
    "themes": ("Overlay themes", "themes"),
    "ember-hd": ("Ember HD Light", "profile"),
    "ember-prism": ("Ember HD Prism", "profile"),
    "ember-sharp": ("Ember HD", "profile"),
    "nightfall": ("Nightfall", "script"),
    "second-wind": ("Second Wind", "script"),
    "bounty": ("Bounty", "script"),
    "shared-training": ("Shared Training", "script"),
    "auto-battle": ("Auto Battle", "script"),
}

DESCRIPTIONS = {
    "languages": "Menu languages: English, Portuguese, German, French, Italian, Spanish, Russian, Polish, Japanese, Chinese and Korean.",
    "themes": "Overlay themes: Lagoon, Solstice, Orchid, Christmas, 30th Anniversary and Black Lantern.",
    "ember-prism": "Use contrast-adaptive sharpening, cool shadows and 4x rendering in automatic widescreen.",
    "ember-sharp": "Select the full HD profile with 4x rendering and selective glow.",
    "ember-hd": "Use Light graphics with 2x textures and sharp scaling. Disable to restore your previous look.",
    "nightfall": "RC3 required. Stake your bonus on a pact, hunt elites and win supplies. Use separate saves.",
    "second-wind": "RC3 required. Restore HP and AP after each victory. Earn supplies for clean wins against groups.",
    "bounty": "RC3 required. Escalating battle rewards, up to double again late in the road. Fulfil seeded contracts for supplies.",
    "shared-training": "RC3 required. Every surviving ally earns the solo EXP share when two or more allies survive.",
    "auto-battle": "RC3 required. Auto at eligible random-battle command menus, with low HP warnings. Hold Cancel to take over.",
}

ENTRY_PATHS = {
    "script": PLUGIN,
    "profile": PROFILE,
}
BUNDLE_FILES = {
    "languages": BUNDLE_FILE,
    "themes": THEME_BUNDLE_FILE,
}


def generate_profile(luau: Path, root: Path, profile: str) -> bytes:
    name = f"{profile}.toml"
    data = subprocess.check_output(
        [luau, root / SCRIPT, "-a", profile], encoding="utf-8"
    )
    if data != (root / name).read_text(encoding="utf-8"):
        raise ValueError(f"{root.name}/{name} differs from the Luau output")
    tomllib.loads(data)
    return data.encode()


def read_emblem(root: Path, key: str) -> bytes:
    asset = root / "assets" / "ui" / f"{key}.txt"
    pixels = asset.read_text(encoding="ascii").removesuffix("\n")
    if len(pixels) != 256 or set(pixels).difference("0123"):
        raise ValueError(f"{asset} must contain 256 pixels with indices 0 to 3")
    return pixels.encode("ascii")


def validate_entry(path: str) -> None:
    entry = PurePosixPath(path)
    if (
        not entry.parts
        or entry.is_absolute()
        or ".." in entry.parts
        or "\\" in path
        or entry.as_posix() != path
    ):
        raise ValueError(f"Invalid archive path: {path}")
    if len(entry.parts) == 1:
        allowed = path == "README.md" or entry.suffix == ".toml"
    elif entry.parts[0] == "scripts":
        allowed = entry.suffix == ".luau"
    else:
        allowed = entry.parts[0] == "assets" and entry.suffix.lower() not in {
            ".lua",
            ".luau",
        }
    if not allowed:
        raise ValueError(f"Unexpected archive entry: {path}")


def build(luau: Path, output: Path, key: str) -> None:
    name, kind = PACKS[key]
    root = ROOT / key
    if kind == "languages":
        root = ROOT / "locales"
    elif kind == "themes":
        root = ROOT / "themes"
    elif key in VARIANTS:
        root = ROOT / "ember-hd"
    manifest = f'api_version = 1\nid = "{key}"\nname = "{name}"\n'
    if kind in BUNDLE_FILES:
        # Description must precede the array, or TOML puts it in the last entry.
        manifest += f'description = "{DESCRIPTIONS[key]}"\n'
        # Entries sort by entry ID, matching the order the separate packs
        # were discovered in (by filename) before they were bundled.
        if kind == "languages":
            for locale_key in sorted(LOCALES):
                manifest += '\n[[languages]]'
                manifest += f'\nid = "{locale_key}"'
                manifest += f'\nname = "{LOCALE_NAMES[locale_key]}"'
                if LOCALES[locale_key] in FONT_LOCALES:
                    manifest += "\nfont = true"
        else:
            for theme_id in sorted(THEMES):
                manifest += '\n[[themes]]'
                manifest += f'\nid = "{theme_id}"'
                manifest += f'\nname = "{THEMES[theme_id]}"'
                manifest += "\nemblem = true"
        manifest += "\n"
    else:
        manifest += f'{kind} = "{ENTRY_PATHS[kind]}"\n'
        manifest += f'description = "{DESCRIPTIONS[key]}"\n'
    entries = {
        "mod.toml": manifest.encode(),
        "README.md": (root / "README.md").read_bytes(),
    }

    if kind == "languages":
        for locale_key in sorted(LOCALES):
            source = ROOT / "locales" / LOCALES[locale_key]
            code = LOCALES[locale_key].lower()
            entries[f"{BUNDLE_DIR}/{code}.toml"] = (source / LOCALIZATION).read_bytes()
            if LOCALES[locale_key] in FONT_LOCALES:
                font = f"{BUNDLE_DIR}/{code}.hex"
                entries[font] = (source / LOCALIZATION_FONT).read_bytes()
                license_path = f"{BUNDLE_DIR}/{code}-font-license.txt"
                entries[license_path] = (source / LOCALIZATION_FONT_LICENSE).read_bytes()

    if kind == "themes":
        for theme_id in sorted(THEMES):
            entries[f"{THEME_BUNDLE_DIR}/{theme_id}.toml"] = generate_profile(
                luau, root, theme_id
            )
            entries[f"{THEME_BUNDLE_DIR}/{theme_id}.txt"] = read_emblem(root, theme_id)

    if key in PROFILES:
        scripts = [SCRIPT, PLUGIN] if kind == "script" else [SCRIPT]
        legacy = (root / "mod.toml").read_bytes()
        metadata = tomllib.loads(legacy.decode())
        if (
            metadata["id"] != key
            or metadata["edition"] != "enhanced"
            or metadata["scripts"] != scripts
        ):
            raise ValueError(f"Incorrect legacy manifest for {key}")
        entries["metadata.toml"] = legacy
        entries[SCRIPT] = (root / SCRIPT).read_bytes()
        for profile in PROFILES[key]:
            entries[f"{profile}.toml"] = generate_profile(luau, root, profile)

    if kind == "script":
        source = (root / PLUGIN).read_bytes()
        if (
            len(source) > MAX_SCRIPT_BYTES
            or not source.startswith(b"--!strict\n")
            or b"\0" in source
        ):
            raise ValueError(f"Invalid v1 runtime source for {key}")
        entries[PLUGIN] = source

    if kind == "profile":
        if key in VARIANTS:
            entries[PROFILE] = generate_profile(luau, root, VARIANTS[key])
            entries[SCRIPT] = (root / SCRIPT).read_bytes()
        else:
            entries[PROFILE] = entries[DEFAULT_EMBER]

    for path in entries:
        validate_entry(path)
    output.mkdir(parents=True, exist_ok=True)
    pack = output / BUNDLE_FILES.get(kind, f"bof3-{key}.pk4")
    with zipfile.ZipFile(pack, "w") as archive:
        for path, content in sorted(entries.items()):
            info = zipfile.ZipInfo(path)
            info.create_system = 3
            info.external_attr = 0o100644 << 16
            archive.writestr(info, content)
    print(pack)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("luau", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    for key in PACKS:
        build(args.luau, args.output, key)
