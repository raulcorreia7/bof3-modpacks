"""Combine installed Studio editions into a portable Enhanced session."""

import argparse
import hashlib
import json
import re
import shutil
import stat
import tempfile
import tomllib
from collections import defaultdict
from pathlib import Path
from zipfile import BadZipFile, ZipFile, ZipInfo

from pack_writer import iter_packs, resolve_pack, write_pack
from texture_pack import MAX_PACK_BYTES

from ..build import PROFILES
from ..paths import STUDIO_DIR, studio_root
from ..styles import EDITIONS, edition_root
from ..verify import KEY, png_size, verify_pack

ITEMS = "illustrated-items"
FAITHFUL_ITEMS = "faithful-items"
FIELDS = {
    "version",
    "edition",
    "profile",
    "groups",
    "mix",
    "addons",
    "textures",
    "media",
}


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def link(source: Path, destination: Path) -> None:
    """Stage an immutable archive without replacing an existing entry."""
    try:
        destination.hardlink_to(source)
    except FileExistsError:
        raise
    except OSError:
        with source.open("rb") as src, destination.open("xb") as dst:
            shutil.copyfileobj(src, dst)


def _file(path):
    if path.absolute() != path.resolve() or not path.is_file():
        raise ValueError(f"Missing file or symbolic link: {path.name}")
    return path


def catalog(root, edition):
    folder = edition_root(root, edition) / "packs"
    data = json.loads(_file(folder / "catalog.json").read_text())
    if (
        not isinstance(data, dict)
        or data.get("scale") != 4
        or data.get("version") != 1
        or not isinstance(data.get("packs"), list)
    ):
        raise ValueError(f"Invalid catalog for {edition}")
    rows = {}
    seen = set()
    for row in data["packs"]:
        name = row.get("file") if isinstance(row, dict) else None
        if not isinstance(name, str) or not re.fullmatch(
            rf"{edition}-[a-z0-9]+(?:-[a-z0-9]+)*\.(?:zip|pk4)", name
        ):
            raise ValueError(f"Invalid archive in {edition} catalog")
        part = name[len(edition) + 1 : -4]
        keys = row.get("textures")
        if (
            part in rows
            or not isinstance(keys, list)
            or bool(keys) == (part in PROFILES)
            or type(row.get("bytes")) is not int
            or not isinstance(row.get("sha256"), str)
        ):
            raise ValueError(f"Invalid catalog entry for {name}")
        for key in keys:
            if not isinstance(key, str) or not KEY.fullmatch(key) or key in seen:
                raise ValueError(f"Invalid or duplicate texture in {name}")
            seen.add(key)
        rows[part] = row
    return rows


def _options(recipe, rows):
    groups = recipe.get("groups", [])
    addons = recipe.get("addons", [])
    for values in (groups, addons):
        if (
            not isinstance(values, list)
            or not all(isinstance(v, str) for v in values)
            or len(set(values)) != len(values)
        ):
            raise ValueError("Expected distinct group and add-on names")
    if len(addons) > 1 or set(addons) - {ITEMS, FAITHFUL_ITEMS}:
        raise ValueError("Choose one item pack")
    parts = {part for part, row in rows.items() if row["textures"]}
    # The launcher also accepts a prefix such as areas-000 or a single archive.
    selected = set()
    for group in groups:
        matches = {p for p in parts if p == group or p.startswith(group + "-")}
        if not matches:
            raise ValueError(f"Unknown group: {group}")
        selected.update(matches)
    selected = selected or parts
    if not selected:
        raise ValueError("No texture packs selected")
    targets = selected | {part.split("-")[0] for part in selected}
    keys = {key for part in selected for key in rows[part]["textures"]}
    for field, allowed in (("mix", targets), ("textures", keys)):
        mapping = recipe.get(field, {})
        if not isinstance(mapping, dict) or mapping.keys() - allowed:
            raise ValueError(f"Expected {field} overrides for enabled packs only")
        if any(edition not in EDITIONS for edition in mapping.values()):
            raise ValueError(f"Invalid edition in {field}")
    return sorted(selected)


def _verify(path, row):
    _file(path)
    try:
        verify_pack(path, row)
        with ZipFile(path) as archive:
            manifest = tomllib.loads(archive.read("mod.toml").decode())
            if ("profile" in manifest) == bool(row["textures"]) or any(
                stat.S_ISLNK(info.external_attr >> 16) for info in archive.infolist()
            ):
                raise ValueError(f"Invalid archive contents for {path.name}")
    except (KeyError, TypeError, BadZipFile) as exc:
        raise ValueError(f"Invalid archive {path.name}") from exc
    return path


def _authored(path, row):
    _file(path)
    return _verify(path, dict(row, bytes=path.stat().st_size, sha256=digest(path)))


def items_archive(path: Path) -> Path:
    _file(path)
    if path.name not in (
        f"{ITEMS}.zip",
        f"{FAITHFUL_ITEMS}.zip",
        f"{ITEMS}.pk4",
        f"{FAITHFUL_ITEMS}.pk4",
    ):
        raise ValueError("Expected a published item pack")
    # The optional art pack has no edition catalog. Accept only the published
    # manifest and item cells, never a script or a second profile.
    manifest = (STUDIO_DIR / "art") / f"{path.stem}.toml"
    with ZipFile(path) as archive:
        names = archive.namelist()
        if (
            not 2 <= len(names) <= 1024
            or len(set(names)) != len(names)
            or "mod.toml" not in names
            or sum(m.file_size for m in archive.infolist()) > MAX_PACK_BYTES
            or any(stat.S_ISLNK(m.external_attr >> 16) for m in archive.infolist())
            or archive.read("mod.toml") != manifest.read_bytes()
        ):
            raise ValueError("Invalid item archive")
        for name in set(names) - {"mod.toml"}:
            if (
                archive.getinfo(name).file_size > 65536
                or not re.fullmatch(r"media/items/[0-4]/[1-9][0-9]?\.png", name)
                or png_size(archive.read(name), name) != (32, 32)
            ):
                raise ValueError("Invalid item graphic")
    return path


def _combine(destination, row, sources):
    entries = {}
    for path, keys in sources.items():
        with ZipFile(path) as archive:
            if path.name == row["file"]:
                entries["mod.toml"] = archive.read("mod.toml")
            for name in archive.namelist():
                if name != "mod.toml" and Path(name).stem in keys:
                    entries[name] = archive.read(name)
            if len(entries) > 1024 or sum(map(len, entries.values())) > MAX_PACK_BYTES:
                raise ValueError(
                    f"Mixed archive exceeds Enhanced limits: {row['file']}"
                )
    write_pack(destination, entries)
    _authored(destination, row)


def overlay(
    root: Path, recipe: dict, directory: Path, overrides: Path | None = None
) -> argparse.Namespace:
    """Stage texture mods and return validated settings for separate media mounts."""
    from ..media import launch_media

    if (
        not isinstance(recipe, dict)
        or set(recipe) - FIELDS
        or type(recipe.get("version")) is not int
        or recipe["version"] != 1
        or recipe.get("edition") not in EDITIONS
        or not isinstance(recipe.get("profile"), str)
        or recipe["profile"] not in PROFILES
    ):
        raise ValueError("Unknown recipe version, fields, edition or profile")
    if directory.is_symlink() or (directory.exists() and any(directory.iterdir())):
        raise ValueError("Expected an empty destination directory")
    settings = launch_media.portable(root, recipe.get("media", {}))
    base = recipe["edition"]
    rows = catalog(root, base)
    parts = _options(recipe, rows)
    catalogs = {base: rows}
    mix = recipe.get("mix", {})
    textures = recipe.get("textures", {})
    replacements = {}
    if overrides is not None:
        if not overrides.is_dir() or overrides.is_symlink():
            raise ValueError("Expected an override directory")
        replacements = {p.name: p for p in iter_packs(overrides)}
        extra = replacements.keys() - {rows[p]["file"] for p in parts}
        if extra:
            raise ValueError(
                f"Expected selected {base} texture archives: {sorted(extra)}"
            )

    def source(edition, part):
        if edition not in catalogs:
            catalogs[edition] = catalog(root, edition)
        row = catalogs[edition].get(part)
        if not row or set(row["textures"]) != set(rows[part]["textures"]):
            raise ValueError(f"Missing or incompatible archive: {edition}-{part}")
        return _verify(edition_root(root, edition) / "packs" / row["file"], row)

    directory.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=directory.parent) as tmp:
        stage = Path(tmp) / "mods"
        stage.mkdir()
        profile = source(base, recipe["profile"])
        link(profile, stage / profile.name)
        for part in parts:
            row = rows[part]
            if edit := replacements.get(row["file"]):
                link(_authored(edit, row), stage / edit.name)
                continue
            edition = mix.get(part, mix.get(part.split("-")[0], base))
            choices = defaultdict(set)
            for key in row["textures"]:
                choices[textures.get(key, edition)].add(key)
            if len(choices) == 1:
                file = source(next(iter(choices)), part)
                link(file, stage / file.name)
                continue
            choices.setdefault(edition, set())
            sources = {source(e, part): keys for e, keys in choices.items()}
            target = catalogs[edition][part]
            _combine(stage / target["file"], target, sources)
        for addon in recipe.get("addons", []):
            items = items_archive(resolve_pack(root / "addons", addon))
            link(items, stage / items.name)
        if directory.exists():
            for path in stage.iterdir():
                path.rename(directory / path.name)
        else:
            stage.rename(directory)
    return settings


def build(root: Path, recipe: dict, output: Path) -> Path:
    """Write a reproducible ZIP, publishing only after all files verify."""
    from ..media import launch_media

    if output.suffix.lower() != ".zip" or output.is_symlink():
        raise ValueError("Choose a ZIP output file")
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
        folder = Path(tmp) / "mods"
        settings = overlay(root, recipe, folder)
        files = {f"mods/{p.name}": p for p in sorted(folder.iterdir())}
        mounts = [f"--mod {p.stem}" for p in files.values()]
        for arg in launch_media.arguments(settings, Path(tmp)):
            if isinstance(arg, Path):
                name = f"media/{arg.name}"
                if name in files:
                    raise ValueError("Duplicate media pack")
                files[name] = arg
                mounts.append(name)
            else:
                mounts.append(arg)
        flags = " ".join(mounts)
        quality = PROFILES[recipe["profile"]]
        display = f"--internal-res 4 --set video.texture_scale=4x --set video.texture_policy=all --set video.radiance_cascades={quality}"
        if quality != "off":
            display += " --set video.light_intensity=55 --set video.light_reach=65"
        notes = ""
        if settings.audio != "stock" or settings.movie != "stock":
            notes = """Keep the mods and media folders together. --pack loads XA streams or the
opening picture. --asset-pack selects instrument and sound banks. The opening
soundtrack follows the XA selection. To restore the stock opening picture,
remove the movie --pack, --opening-tier and --set qol.skip_logo=false.

"""
        text = f"""Breath of Fire III Enhanced

Extract this ZIP into its own folder. From that folder, use the paths to
your Enhanced executable and game disc in the following command.

bof3-enhanced --mods-dir mods {display} {flags} "game.cue"

{notes}Import recipe.json in Studio Mix or Play to adjust the selection and rebuild.
Use sha256sum -c SHA256SUMS.txt to check the extracted archives.
"""
        temp = Path(tmp) / "mix.zip"
        with ZipFile(temp, "w") as archive:
            archive.writestr(ZipInfo("README.txt"), text)
            archive.writestr(
                ZipInfo("recipe.json"),
                json.dumps(recipe, indent=2, sort_keys=True) + "\n",
            )
            checksums = []
            for name, path in files.items():
                checksum = hashlib.sha256()
                with path.open("rb") as src, archive.open(ZipInfo(name), "w") as dst:
                    while chunk := src.read(1024 * 1024):
                        dst.write(chunk)
                        checksum.update(chunk)
                checksums.append(f"{checksum.hexdigest()}  {name}\n")
            archive.writestr(ZipInfo("SHA256SUMS.txt"), "".join(checksums))
        temp.replace(output)
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("recipe", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--root", type=Path, default=studio_root())
    args = parser.parse_args()
    try:
        print(build(args.root, json.loads(args.recipe.read_text()), args.output))
    except (ValueError, OSError, BadZipFile, KeyError, TypeError) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    main()
