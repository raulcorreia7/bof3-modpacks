"""Export one exact Studio binding using the selected Mix artwork."""

import argparse
import hashlib
import json
import re
import tempfile
from collections import defaultdict
from functools import lru_cache
from io import BytesIO
from pathlib import Path
from zipfile import BadZipFile, ZipFile, ZipInfo

from pack_writer import write_pack
from texture_pack import MAX_PACK_BYTES

from ..media import launch_media
from ..styles import EDITIONS, edition_root
from ..verify import check
from . import mix
from .game_data import unique

PART_BYTES = 8 * 1024**2
MEMBERS = 1024


class ExcludedGroup(ValueError):
    def __init__(self):
        super().__init__("include all groups used by this set")


def _version(path):
    info = mix._file(path).stat()
    return info.st_dev, info.st_ino, info.st_size, info.st_mtime_ns, info.st_ctime_ns


@lru_cache(maxsize=1)
def _bindings(path, _stamp):
    catalog = json.loads(path.read_bytes())
    if type(catalog.get("version")) is not int or catalog["version"] != 1:
        raise ValueError("Unsupported bindings")
    sets = defaultdict(list)
    for record in catalog["sets"]:
        sets[record["id"]].append(record["keys"])
    return catalog["keys"], sets


@lru_cache(maxsize=3)
def _catalog(root, edition, _stamp):
    # A rebuilt catalog may change the expected textures for an unchanged pack.
    return mix.catalog(root, edition), set()


def _catalog_for(root, edition):
    path = edition_root(root, edition) / "packs/catalog.json"
    return _catalog(root, edition, _version(path))


def binding(root, identifier):
    if not isinstance(identifier, str) or not re.fullmatch(
        r"[a-z]+:[A-Za-z0-9_#-]{1,128}", identifier
    ):
        raise ValueError("Invalid selection ID")
    path = root / "bindings/index.json"
    keys, sets = _bindings(path, _version(path))
    selected = sets.get(identifier, ())
    if len(selected) != 1:
        raise ValueError("Unknown or ambiguous selection")
    positions = selected[0]
    if (
        not isinstance(positions, list)
        or not positions
        or any(type(i) is not int or not 0 <= i < len(keys) for i in positions)
    ):
        raise ValueError("Invalid binding indices")
    draws = {keys[i] for i in positions}
    if len(draws) != len(positions) or not all(
        isinstance(k, str) and mix.KEY.fullmatch(k) for k in draws
    ):
        raise ValueError("Invalid or duplicate bound key")
    return draws


def _selection(root, value):
    if not isinstance(value, list):
        return value, binding(root, value)
    if not value or not all(isinstance(k, str) and mix.KEY.fullmatch(k) for k in value):
        raise ValueError("Expected a list of texture keys")
    keys = set(value)
    if len(keys) != len(value):
        raise ValueError("Duplicate texture key")
    digest = hashlib.sha256("\n".join(sorted(keys)).encode()).hexdigest()[:16]
    return f"draws:{digest}", keys


def resolve(root, recipe, wanted):
    if (
        not isinstance(recipe, dict)
        or recipe.keys() - mix.FIELDS
        or type(recipe.get("version")) is not int
        or recipe["version"] != 1
        or recipe.get("edition") not in EDITIONS
        or not isinstance(recipe.get("profile"), str)
        or recipe["profile"] not in mix.PROFILES
    ):
        raise ValueError("Unknown recipe version, fields, edition or profile")
    launch_media.portable(root, recipe.get("media", {}))
    base = recipe["edition"]
    catalog, _ = _catalog_for(root, base)
    try:
        parts = mix._options(recipe, catalog)
    except ValueError:
        # An override in a disabled group can otherwise hide the actionable error.
        enabled = mix._options({"groups": recipe.get("groups", [])}, catalog)
        if wanted.difference(*(catalog[p]["textures"] for p in enabled)):
            raise ExcludedGroup() from None
        raise
    overrides = recipe.get("textures", {})
    styles = recipe.get("mix", {})
    owners = defaultdict(lambda: defaultdict(list))
    selected = {}
    for part in parts:
        style = styles.get(part, styles.get(part.split("-")[0], base))
        for key in wanted.intersection(catalog[part]["textures"]):
            edition = overrides.get(key, style)
            owners[edition][part].append(key)
            selected[key] = edition
    if selected.keys() != wanted:
        raise ExcludedGroup()
    portable = {
        "version": 1,
        "edition": base,
        "profile": recipe["profile"],
        "groups": sorted({p for groups in owners.values() for p in groups}),
        "textures": {k: e for k, e in selected.items() if e != base},
    }
    return catalog, owners, portable


def _source(path, row, verified):
    if path not in verified:
        mix._verify(path, row)
        verified.add(path)
        return ZipFile(path)
    # Reuse the PNG checks only if the exact bytes we read still match.
    check(mix._file(path).stat().st_size == row["bytes"], path)
    data = path.read_bytes()
    check(hashlib.sha256(data).hexdigest() == row["sha256"], path)
    return ZipFile(BytesIO(data))


def layers(source, names, key, render):
    entries = {f"media/render/{key}.png": render}
    for layer in ("coverage", "brightmaps"):
        name = f"media/{layer}/{key}.png"
        if name in names:
            entries[name] = source.read(name)
    return entries


def images(root, catalog, owners, base):
    for edition, parts in sorted(owners.items()):
        table, verified = _catalog_for(root, edition)
        if edition == base and table is not catalog:
            table, verified = catalog, set()
        for part, keys in sorted(parts.items()):
            row = table.get(part)
            if not row or (
                edition != base
                and set(row["textures"]) != set(catalog[part]["textures"])
            ):
                raise ValueError(f"Incompatible archive {edition}-{part}")
            path = edition_root(root, edition) / "packs" / row["file"]
            with _source(path, row, verified) as source:
                names = set(source.namelist())
                for key in sorted(keys):
                    render = source.read(f"media/render/{key}.png")
                    yield key, path.name, layers(source, names, key, render)


def batches(draws):
    entries = {}
    sources = {}
    size = 0
    for key, owner, layers in draws:
        length = sum(map(len, layers.values()))
        # Never split an image from its masks. Reserve one member for mod.toml.
        if entries and (
            len(entries) + len(layers) + 1 > MEMBERS or size + length > PART_BYTES
        ):
            yield entries, sources
            entries, sources, size = {}, {}, 0
        sources[key] = owner
        entries.update(layers)
        size += length
    if entries:
        yield entries, sources


def document(value):
    return json.dumps(value, sort_keys=True, indent=2) + "\n"


def _content_id(assets):
    digest = hashlib.sha256()
    for name, payload in sorted(assets.items()):
        digest.update(name.encode())
        digest.update(hashlib.sha256(payload).digest())
    return digest.hexdigest()[:12]


def write_parts(archive, folder, stem, draws, stamp=None):
    keys = {}
    mounts = []
    for number, (assets, sources) in enumerate(batches(draws), 1):
        code = stamp or _content_id(assets)
        mod = f"subset-{stem}-{code}-{number:03}"
        file = folder / (mod + ".zip")
        assets["mod.toml"] = (
            f'api_version = 1\nid = "{mod}"\nname = "Studio {stem} {number}"\ntextures = true\n'.encode()
        )
        if sum(map(len, assets.values())) > MAX_PACK_BYTES:
            raise ValueError("Texture and masks exceed Enhanced limits")
        write_pack(file, assets)
        mix._authored(file, {"textures": sorted(sources)})
        archive.writestr(ZipInfo("mods/" + file.name), file.read_bytes())
        mounts.append("--mod " + mod)
        keys.update({k: {"owner": v, "pack": file.name} for k, v in sources.items()})
    return keys, mounts


def bundle(archive, folder, identifier, portable, draws):
    stem = re.sub("[^a-z0-9]+", "-", identifier.lower()).strip("-")[:40]
    stamp = hashlib.sha256((identifier + document(portable)).encode()).hexdigest()[:12]
    keys, mounts = write_parts(archive, folder, stem, draws, stamp)
    archive.writestr(
        ZipInfo("selection.json"),
        document({"version": 1, "id": identifier, "keys": keys}),
    )
    archive.writestr(ZipInfo("recipe.json"), document(portable))
    selection = (
        "--keys selection.json"
        if identifier.startswith("draws:")
        else f'"{identifier}"'
    )
    notes = f"""Breath of Fire III Enhanced
Selection {identifier}
{len(keys)} draw keys across {len(mounts)} texture packs

Extract this ZIP. Enable the contained pack ZIPs after your base textures. For a
standalone launch from this folder, replace game.cue with your local disc.

bof3-enhanced --mods-dir mods --internal-res 4 --set video.texture_scale=4x --set video.texture_policy=all {" ".join(mounts)} "game.cue"

Only texture pixels and their existing coverage and brightmaps are included.
Shared draw keys change everywhere those pixels appear. If two selections
use the same key, the later enabled pack wins.

selection.json lists the owning source archive and output pack for each key.
recipe.json carries the relevant Mix choices. A full mix also enables other
textures in those groups. Rebuild just this set from your Studio project with

python -m studio subset ROOT {selection} recipe.json selection.zip
"""
    archive.writestr(ZipInfo("README.txt"), notes)


def build(root, identifier, recipe, output):
    if output.suffix.lower() != ".zip" or output.is_symlink():
        raise ValueError("Choose a ZIP output file")
    identifier, wanted = _selection(root, identifier)
    catalog, owners, portable = resolve(root, recipe, wanted)
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
        folder = Path(tmp)
        stage = folder / "selection.zip"
        with ZipFile(stage, "w") as archive:
            bundle(
                archive,
                folder,
                identifier,
                portable,
                images(root, catalog, owners, recipe["edition"]),
            )
        stage.replace(output)
    return output


def from_payload(root, payload, output):
    request = json.loads(payload, object_pairs_hook=unique)
    if isinstance(request, dict):
        for field, kind in (("id", str), ("keys", list)):
            if request.keys() == {field, "recipe"} and isinstance(request[field], kind):
                return build(root, request[field], request["recipe"], output)
    raise ValueError("Expected a recipe and either an id or texture keys")


def _read_keys(path):
    data = json.loads(Path(path).read_bytes(), object_pairs_hook=unique)
    if (
        isinstance(data, dict)
        and data.get("version") == 1
        and isinstance(data.get("keys"), dict)
    ):
        return list(data["keys"])
    if not isinstance(data, list):
        raise TypeError("Expected selection.json or an array of texture keys")
    return data


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument(
        "--keys",
        action="store_true",
        help="Read selection.json or an array of texture keys",
    )
    parser.add_argument("selection")
    parser.add_argument("recipe", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        recipe = json.loads(args.recipe.read_bytes(), object_pairs_hook=unique)
        selection = _read_keys(args.selection) if args.keys else args.selection
        print(build(args.root.expanduser().resolve(), selection, recipe, args.output))
    except (ValueError, OSError, BadZipFile, KeyError, TypeError) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    main()
