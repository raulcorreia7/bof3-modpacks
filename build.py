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
THEME = "theme.toml"
EMBLEM = "assets/ui/emblem.txt"
EMBLEM_THEMES = {
    "lagoon",
    "solstice",
    "orchid",
    "christmas",
    "30th-anniversary",
    "black-lantern",
}
PROFILE = "profile.toml"
LOCALIZATION = "assets/localization.toml"
LOCALIZATION_FONT = "assets/localization.hex"
LOCALIZATION_FONT_LICENSE = "assets/FONT-LICENSE.txt"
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
    "ember-aurora": "aurora",
    "ember-prism": "prism",
    "ember-comfort": "comfort",
    "ember-sharp": "hd",
}

PROFILES = {
    "ember-hd": ("hd", "light", "comfort", "aurora", "prism"),
    "teepo": ("teepo",),
    "nightfall": ("ash", "gilt", "hollow", "eclipse"),
}

# Each archive publishes one selectable entry point. Older files remain available by path.
# Language names use Latin script so they can be read before the pack's font is active.
PACKS = {
    "locale-en": ("English Reference", "localization"),
    "locale-pt-pt": ("PT Portugal", "localization"),
    "locale-pt-br": ("PT Brasil", "localization"),
    "locale-de-de": ("Deutsch", "localization"),
    "locale-fr-fr": ("Français", "localization"),
    "locale-it-it": ("Italiano (Italia)", "localization"),
    "locale-es-es": ("Español", "localization"),
    "locale-ru-ru": ("Russkiy (Russia)", "localization"),
    "locale-pl-pl": ("Polski (Polska)", "localization"),
    "locale-ja-jp": ("Nihongo (Japan)", "localization"),
    "locale-zh-cn": ("Zhongwen (Hans)", "localization"),
    "locale-zh-tw": ("Zhongwen (Hant)", "localization"),
    "locale-ko-kr": ("Hangugeo", "localization"),
    "ember-hd": ("Ember HD Light", "profile"),
    "ember-aurora": ("Ember HD Aurora", "profile"),
    "ember-prism": ("Ember HD Prism", "profile"),
    "ember-comfort": ("Ember HD Comfort", "profile"),
    "ember-sharp": ("Ember HD", "profile"),
    "teepo": ("Teepo Scout", "script"),
    "nightfall": ("Nightfall", "script"),
    "second-wind": ("Second Wind", "script"),
    "bounty": ("Bounty", "script"),
    "shared-training": ("Shared Training", "script"),
    "field-triage": ("Field Triage", "script"),
    "wildcard": ("Wildcard", "script"),
    "auto-battle": ("Auto Battle", "script"),
    "lagoon": ("Lagoon", "theme"),
    "solstice": ("Solstice", "theme"),
    "orchid": ("Orchid", "theme"),
    "christmas": ("Christmas", "theme"),
    "30th-anniversary": ("30th Anniversary", "theme"),
    "black-lantern": ("Black Lantern", "theme"),
}

DESCRIPTIONS = {
    "locale-en": "Use the English reference for supported Enhanced settings, search and title text.",
    "locale-pt-pt": "Menus, definições, pesquisa e atalho no ecrã de título do Enhanced em português europeu.",
    "locale-pt-br": "Menus, configurações, busca e atalho na tela de título do Enhanced em português do Brasil.",
    "locale-de-de": "Deutsche Menüs, Einstellungen und Suche für Enhanced mit Schnellzugriff auf dem Titelbildschirm.",
    "locale-fr-fr": "Menus, paramètres, recherche et raccourci de l’écran titre d’Enhanced en français de France.",
    "locale-it-it": "Menu, impostazioni, ricerca e scorciatoia dalla schermata del titolo di Enhanced in italiano.",
    "locale-es-es": "Menús, ajustes, búsqueda y acceso desde la pantalla de título de Enhanced en español de España.",
    "locale-ru-ru": "Enhanced menus, settings, search and title shortcut in Russian.",
    "locale-pl-pl": "Menu, ustawienia, wyszukiwanie i skrót na ekranie tytułowym Enhanced po polsku.",
    "locale-ja-jp": "Enhanced menus, settings, search and title shortcut in Japanese.",
    "locale-zh-cn": "Enhanced menus, settings, search and title shortcut in Simplified Chinese for China.",
    "locale-zh-tw": "Enhanced menus, settings, search and title shortcut in Traditional Chinese for Taiwan.",
    "locale-ko-kr": "Enhanced menus, settings, search and title shortcut in Korean for South Korea.",
    "ember-aurora": "Highlight violet and gold with a palette glow mask, 4x rendering and automatic widescreen.",
    "ember-prism": "Use contrast-adaptive sharpening, cool shadows and 4x rendering in automatic widescreen.",
    "ember-comfort": "Switch to the Comfort graphics profile. Disable to restore your previous look.",
    "ember-sharp": "Select the full HD profile with 4x rendering and selective glow.",
    "ember-hd": "Use Light graphics with 2x textures and sharp scaling. Disable to restore your previous look.",
    "teepo": "RC3 required. Follow scout tips and earn supplies at the Lighthouse and Tidal Caves. Keeps your current party.",
    "nightfall": "RC3 required. Stake your bonus on a pact, hunt elites and win supplies. Use separate saves.",
    "second-wind": "RC3 required. Restore HP and AP after each victory. Earn supplies for clean wins against groups.",
    "bounty": "RC3 required. Double battle rewards up to 1000 extra per pool. Fulfil seeded contracts for supplies.",
    "shared-training": "RC3 required. Earn extra EXP when two or more allies survive. Makes up part of the group EXP split.",
    "field-triage": "RC3 required. Recover party HP and AP after a fallen ally or a long fight with widespread injuries.",
    "wildcard": "RC3 required. Roll for a reward or setback based on turns, injuries and your route seed.",
    "auto-battle": "RC3 required. Auto with low HP warnings and supply drills. Hold Cancel to take over.",
    "lagoon": "Give the Enhanced overlay deep teal panels, mint highlights and a breaking-wave emblem.",
    "solstice": "Give the Enhanced overlay walnut panels, warm amber and a sunrise emblem.",
    "orchid": "Give the Enhanced overlay dark violet panels, pink highlights and an orchid emblem.",
    "christmas": "Dress the Enhanced overlay in evergreen, warm white and a pixel tree.",
    "30th-anniversary": "Celebrate 30 years with gold on deep plum and a pixel crown.",
    "black-lantern": "Pair with Nightfall or use on its own. Blue-black panels, copper highlights and a glowing lantern emblem.",
}

ENTRY_PATHS = {
    "localization": LOCALIZATION,
    "script": PLUGIN,
    "theme": THEME,
    "profile": PROFILE,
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
    asset = root / PurePosixPath(EMBLEM).parent / f"{key}.txt"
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
    root = ROOT / (
        "themes" if kind == "theme" else "ember-hd" if key in VARIANTS else key
    )
    if kind == "localization":
        root = ROOT / "locales" / LOCALES[key]
    manifest = f'api_version = 1\nid = "{key}"\nname = "{name}"\n'
    manifest += f'{kind} = "{ENTRY_PATHS[kind]}"\n'
    manifest += f'description = "{DESCRIPTIONS[key]}"\n'
    entries = {
        "mod.toml": manifest.encode(),
        "README.md": (root / "README.md").read_bytes(),
    }

    if kind == "localization":
        entries[LOCALIZATION] = (root / LOCALIZATION).read_bytes()
        if LOCALES[key] in FONT_LOCALES:
            for path in (LOCALIZATION_FONT, LOCALIZATION_FONT_LICENSE):
                entries[path] = (root / path).read_bytes()
            entries["mod.toml"] += f'font = "{LOCALIZATION_FONT}"\n'.encode()

    if kind == "theme":
        entries[SCRIPT] = (root / SCRIPT).read_bytes()
        entries[THEME] = generate_profile(luau, root, key)
        if key in EMBLEM_THEMES:
            entries[EMBLEM] = read_emblem(root, key)
            entries["mod.toml"] += f'emblem = "{EMBLEM}"\n'.encode()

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
            entries[PROFILE] = generate_profile(luau, root, VARIANTS[key]).split(
                b"[audio]", 1
            )[0]
            entries[SCRIPT] = (root / SCRIPT).read_bytes()
        else:
            entries[PROFILE] = entries[DEFAULT_EMBER]

    for path in entries:
        validate_entry(path)
    output.mkdir(parents=True, exist_ok=True)
    pack = output / f"bof3-{key}.pk4"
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
