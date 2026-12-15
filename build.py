"""Build the Enhanced language and theme bundles and optional remaster kit."""

import argparse
from io import BytesIO
from pathlib import Path, PurePosixPath

from pack_writer import write_pack
from remaster import profile_entries

ROOT = Path(__file__).resolve().parent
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
    "languages": ("Languages", BUNDLE_FILE),
    "themes": ("Overlay themes", THEME_BUNDLE_FILE),
}
SCRIPT_PACKS = (
    "battle-chain",
    "elite-affixes",
    "field-triage",
    "haptic-feedback",
    "master-guard",
    "second-wind",
    "seeded-remix",
    "shared-training",
    "tactical-hard",
)

DESCRIPTIONS = {
    "languages": "Menu languages: English, Portuguese, German, French, Italian, Spanish, Russian, Polish, Japanese, Chinese and Korean.",
    "themes": "Overlay themes: Lagoon, Solstice, Orchid, Christmas, 30th Anniversary and Black Lantern.",
}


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
    if path not in ("mod.toml", "README.md") and (
        len(entry.parts) == 1
        or entry.parts[0] != "assets"
        or entry.suffix.lower() in {".lua", ".luau"}
    ):
        raise ValueError(f"Unexpected archive entry: {path}")


def build(output: Path, key: str) -> None:
    name, filename = PACKS[key]
    root = ROOT / ("locales" if key == "languages" else "themes")
    manifest = f'api_version = 1\nid = "{key}"\nname = "{name}"\n'
    # Description must precede the array, or TOML puts it in the last entry.
    manifest += f'description = "{DESCRIPTIONS[key]}"\n'
    # Entries sort by entry ID, matching the order the separate packs
    # were discovered in (by filename) before they were bundled.
    if key == "languages":
        for locale_key in sorted(LOCALES):
            manifest += "\n[[languages]]"
            manifest += f'\nid = "{locale_key}"'
            manifest += f'\nname = "{LOCALE_NAMES[locale_key]}"'
            if LOCALES[locale_key] in FONT_LOCALES:
                manifest += "\nfont = true"
    else:
        for theme_id in sorted(THEMES):
            manifest += "\n[[themes]]"
            manifest += f'\nid = "{theme_id}"'
            manifest += f'\nname = "{THEMES[theme_id]}"'
            manifest += "\nemblem = true"
    manifest += "\n"
    entries = {
        "mod.toml": manifest.encode(),
        "README.md": (root / "README.md").read_bytes(),
    }

    if key == "languages":
        for locale_key in sorted(LOCALES):
            source = root / LOCALES[locale_key]
            code = LOCALES[locale_key].lower()
            entries[f"{BUNDLE_DIR}/{code}.toml"] = (source / LOCALIZATION).read_bytes()
            if LOCALES[locale_key] in FONT_LOCALES:
                font = f"{BUNDLE_DIR}/{code}.hex"
                entries[font] = (source / LOCALIZATION_FONT).read_bytes()
                license_path = f"{BUNDLE_DIR}/{code}-font-license.txt"
                entries[license_path] = (
                    source / LOCALIZATION_FONT_LICENSE
                ).read_bytes()
    else:
        for theme_id in sorted(THEMES):
            entries[f"{THEME_BUNDLE_DIR}/{theme_id}.toml"] = (
                root / f"{theme_id}.toml"
            ).read_bytes()
            entries[f"{THEME_BUNDLE_DIR}/{theme_id}.txt"] = read_emblem(root, theme_id)

    for path in entries:
        validate_entry(path)
    output.mkdir(parents=True, exist_ok=True)
    pack = output / filename
    write_pack(pack, entries)
    print(pack)


def validate_script_entry(path: str) -> None:
    entry = PurePosixPath(path)
    if (
        not entry.parts
        or entry.is_absolute()
        or ".." in entry.parts
        or "\\" in path
        or entry.as_posix() != path
    ):
        raise ValueError(f"Invalid archive path: {path}")
    if path not in ("mod.toml", "scripts/control.luau", "scripts/data.luau"):
        raise ValueError(f"Unexpected script pack entry: {path}")


def build_script_pack(output: Path, key: str) -> None:
    root = ROOT / "packs" / key
    entries = {
        "mod.toml": (root / "mod.toml").read_bytes(),
        "scripts/control.luau": (root / "scripts" / "control.luau").read_bytes(),
    }
    data_script = root / "scripts" / "data.luau"
    if data_script.exists():
        entries["scripts/data.luau"] = data_script.read_bytes()
    for path in entries:
        validate_script_entry(path)
    output.mkdir(parents=True, exist_ok=True)
    pack = output / f"{key}.pk4"
    write_pack(pack, entries)
    print(pack)


def build_remaster(output: Path) -> None:
    profile = BytesIO()
    write_pack(profile, profile_entries(light=False))
    entries = {
        "README.md": (ROOT / "docs/remaster.md").read_bytes(),
        "mods/remaster.pk4": profile.getvalue(),
    }
    for path in (
        "LICENSE",
        "pack_writer.py",
        "remaster.py",
        "remaster/mod.toml",
        "remaster/profile.toml",
        "remaster/light.toml",
    ):
        entries[path] = (ROOT / path).read_bytes()
    output.mkdir(parents=True, exist_ok=True)
    pack = output / "remaster.zip"
    write_pack(pack, entries)
    print(pack)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, nargs="?", default=ROOT / "dist")
    parser.add_argument(
        "--remaster", action="store_true", help="Also build remaster.zip"
    )
    args = parser.parse_args()
    for key in PACKS:
        build(args.output, key)
    for key in SCRIPT_PACKS:
        build_script_pack(args.output, key)
    if args.remaster:
        build_remaster(args.output)
