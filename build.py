"""Build the Enhanced language bundle and optional remaster kit."""

import argparse
import hashlib
import json
import os
import tempfile
from concurrent.futures import ThreadPoolExecutor
from io import BytesIO
from pathlib import Path, PurePosixPath

from pack_writer import write_pack
from remaster import profile_entries

ROOT = Path(__file__).resolve().parent
STAMP_FILE = ".build-stamp.json"
STAMP_VERSION = 1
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
# so saved language choices and system-locale matching are unchanged.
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
DATA_PACKS = ("modern-atmosphere", "brightmaps", "widescreen-hud")
DATA_PACK_INDEXES = {
    "modern-atmosphere": "atmosphere.toml",
    "brightmaps": "brightmaps.toml",
    "widescreen-hud": "hud_layout.toml",
}

DESCRIPTIONS = {
    "languages": "Menu languages: English, Portuguese, German, French, Italian, Spanish, Russian, Polish, Japanese, Chinese and Korean.",
}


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


def language_entries(key: str) -> dict[str, bytes]:
    name, _ = PACKS[key]
    root = ROOT / "locales"
    manifest = (
        f'schema = 1\nid = "{key}"\nname = "{name}"\n'
        'version = "1.0.0"\ncategory = "language"\n'
    )
    # Description must precede the array, or TOML puts it in the last entry.
    manifest += f'description = "{DESCRIPTIONS[key]}"\n'
    # Entries sort by entry ID, matching the order the separate packs
    # were discovered in (by filename) before they were bundled.
    for locale_key in sorted(LOCALES):
        manifest += "\n[[languages]]"
        manifest += f'\nid = "{locale_key}"'
        manifest += f'\nname = "{LOCALE_NAMES[locale_key]}"'
        if LOCALES[locale_key] in FONT_LOCALES:
            manifest += "\nfont = true"
    manifest += "\n"
    entries = {
        "mod.toml": manifest.encode(),
        "README.md": (root / "README.md").read_bytes(),
    }

    for locale_key in sorted(LOCALES):
        source = root / LOCALES[locale_key]
        code = LOCALES[locale_key].lower()
        entries[f"{BUNDLE_DIR}/{code}.toml"] = (source / LOCALIZATION).read_bytes()
        if LOCALES[locale_key] in FONT_LOCALES:
            font = f"{BUNDLE_DIR}/{code}.hex"
            entries[font] = (source / LOCALIZATION_FONT).read_bytes()
            license_path = f"{BUNDLE_DIR}/{code}-font-license.txt"
            entries[license_path] = (source / LOCALIZATION_FONT_LICENSE).read_bytes()

    for path in entries:
        validate_entry(path)
    return entries


def _write_entries(
    output: Path, filename: str, entries: dict[str, bytes], announce: bool
) -> Path:
    output.mkdir(parents=True, exist_ok=True)
    pack = output / filename
    write_pack(pack, entries)
    if announce:
        print(pack)
    return pack


def build(output: Path, key: str) -> Path:
    _, filename = PACKS[key]
    return _write_entries(output, filename, language_entries(key), announce=True)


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


def script_entries(key: str) -> dict[str, bytes]:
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
    return entries


def build_script_pack(output: Path, key: str) -> Path:
    return _write_entries(output, f"{key}.pk4", script_entries(key), announce=True)


def validate_data_entry(path: str) -> None:
    entry = PurePosixPath(path)
    if (
        not entry.parts
        or entry.is_absolute()
        or ".." in entry.parts
        or "\\" in path
        or entry.as_posix() != path
    ):
        raise ValueError(f"Invalid archive path: {path}")
    if path in (
        "mod.toml",
        "README.md",
        "atmosphere.toml",
        "brightmaps.toml",
        "mapping.toml",
        "hud_layout.toml",
        "theme.toml",
    ):
        return
    if (
        len(entry.parts) == 2
        and entry.parts[0] in ("presets", "rules")
        and entry.suffix == ".toml"
    ):
        return
    if (
        len(entry.parts) == 3
        and entry.parts[0] == "assets"
        and entry.parts[1] == "ui"
        and entry.suffix == ".png"
    ):
        return
    raise ValueError(f"Unexpected data pack entry: {path}")


def data_entries(key: str) -> dict[str, bytes]:
    root = ROOT / "packs" / key
    entries: dict[str, bytes] = {}
    for file_path in sorted(p for p in root.rglob("*") if p.is_file()):
        rel = file_path.relative_to(root).as_posix()
        validate_data_entry(rel)
        entries[rel] = file_path.read_bytes()
    if key == "widescreen-hud":
        from tools.generate_widescreen_hud import generate_hud_assets

        for rel, data in sorted(generate_hud_assets().items()):
            validate_data_entry(rel)
            entries[rel] = data
    index_name = DATA_PACK_INDEXES.get(key)
    if "mod.toml" not in entries or index_name is None or index_name not in entries:
        raise ValueError(f"Data pack {key} is missing mod.toml or {index_name}")
    return entries


def build_data_pack(output: Path, key: str) -> Path:
    return _write_entries(output, f"{key}.pk4", data_entries(key), announce=True)


def remaster_entries() -> dict[str, bytes]:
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
    return entries


def build_remaster(output: Path) -> Path:
    return _write_entries(output, "remaster.zip", remaster_entries(), announce=True)


def _sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as source:
        while chunk := source.read(1 << 20):
            digest.update(chunk)
    return digest.hexdigest()


def _pack_digest(filename: str, entries: dict[str, bytes]) -> str:
    digest = hashlib.sha256()
    digest.update(f"{STAMP_VERSION}\0{filename}\0".encode())
    digest.update((ROOT / "pack_writer.py").read_bytes())
    digest.update(b"\0")
    for path in sorted(entries):
        data = entries[path]
        digest.update(f"{path}\0{len(data)}\0".encode())
        digest.update(data)
    return digest.hexdigest()


def _load_stamp(output: Path) -> dict[str, dict]:
    try:
        data = json.loads((output / STAMP_FILE).read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {}
    if (
        not isinstance(data, dict)
        or data.get("version") != STAMP_VERSION
        or not isinstance(data.get("packs"), dict)
    ):
        return {}
    return {
        name: record
        for name, record in data["packs"].items()
        if isinstance(name, str) and isinstance(record, dict)
    }


def _save_stamp(output: Path, records: dict[str, dict]) -> None:
    payload = (
        json.dumps(
            {"version": STAMP_VERSION, "packs": records}, indent=2, sort_keys=True
        )
        + "\n"
    ).encode()
    fd, temp = tempfile.mkstemp(prefix=".build-stamp-", suffix=".tmp", dir=output)
    try:
        with os.fdopen(fd, "wb") as stream:
            stream.write(payload)
        os.chmod(temp, 0o644)
        os.replace(temp, output / STAMP_FILE)
    except BaseException:
        try:
            os.unlink(temp)
        except FileNotFoundError:
            pass
        raise


def _unchanged(pack: Path, digest: str, record: dict) -> bool:
    if record.get("digest") != digest:
        return False
    try:
        return record.get("size") == pack.stat().st_size and record.get(
            "output_sha256"
        ) == _sha256_file(pack)
    except OSError:
        return False


def _build_pack(
    job: tuple[str, str], output: Path, records: dict[str, dict], force: bool
) -> tuple[Path, dict | None]:
    kind, key = job
    if kind == "language":
        filename = PACKS[key][1]
        entries = language_entries(key)
    elif kind == "script":
        filename = f"{key}.pk4"
        entries = script_entries(key)
    elif kind == "data":
        filename = f"{key}.pk4"
        entries = data_entries(key)
    else:
        filename = "remaster.zip"
        entries = remaster_entries()
    digest = _pack_digest(filename, entries)
    pack = output / filename
    record = records.get(filename)
    if not force and record is not None and _unchanged(pack, digest, record):
        return pack, None
    _write_entries(output, filename, entries, announce=False)
    return pack, {
        "digest": digest,
        "output_sha256": _sha256_file(pack),
        "size": pack.stat().st_size,
    }


def _jobs(remaster: bool) -> list[tuple[str, str]]:
    jobs = [("language", key) for key in PACKS]
    jobs.extend(("script", key) for key in SCRIPT_PACKS)
    jobs.extend(("data", key) for key in DATA_PACKS)
    if remaster:
        jobs.append(("remaster", ""))
    return jobs


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, nargs="?", default=ROOT / "dist")
    parser.add_argument(
        "--remaster", action="store_true", help="Also build remaster.zip"
    )
    parser.add_argument(
        "--force", action="store_true", help="Rebuild every pack even when unchanged"
    )
    args = parser.parse_args(argv)
    output: Path = args.output
    output.mkdir(parents=True, exist_ok=True)
    records = _load_stamp(output)
    jobs = _jobs(args.remaster)
    workers = min(len(jobs), os.cpu_count() or 1)
    errors: list[BaseException] = []
    outcomes: list[tuple[Path, dict | None]] = []
    with ThreadPoolExecutor(max_workers=workers) as pool:
        futures = [
            pool.submit(_build_pack, job, output, records, args.force) for job in jobs
        ]
        for future in futures:
            error = future.exception()
            if error is not None:
                errors.append(error)
            else:
                outcomes.append(future.result())
    records = dict(records)
    changed = False
    for pack, record in outcomes:
        if record is None:
            print(f"{pack} (unchanged)")
            continue
        records[pack.name] = record
        changed = True
        print(pack)
    if changed:
        _save_stamp(output, records)
    if errors:
        raise errors[0]
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
