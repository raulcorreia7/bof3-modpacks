"""Build the command palette from published indexes, without reading draft content."""

import argparse
import json
import re
from pathlib import Path
from urllib.parse import quote, urlencode

from ..styles import EDITION_INFO, installed
from . import indexes


def _read(root, name, default):
    path = root / name
    if path.name == "index.json" and path.parent.name in indexes.CATALOGS:
        payload = indexes.published(path.parent)
        return default if payload is None else json.loads(payload)
    if not path.is_file() or path.is_symlink() or path.parent.is_symlink():
        return default
    return json.loads(path.read_bytes())


def _media(root, name, prefix):
    path = root / name
    if path.parent.is_symlink() or not indexes.locate(path).is_file():
        return []
    return indexes.read(path, prefix)


def _characters(sheets):
    for sheet, meta in sheets.items():
        name = meta["character"]
        clips = meta["animations"]
        base = f"sprites?sheet={sheet}"
        yield [name, base, meta["group"], f"{len(clips)} clips · {sheet}"]
        for i, clip in enumerate(clips):
            if clip.get("canonical", f"{sheet}#{i}") != f"{sheet}#{i}":
                continue
            yield [f"{name} · {clip['name']}", f"{base}&clip={i}", "Motion", sheet]


def _world(root, maps):
    fields = {
        row[1]
        for row in _read(root, "scenes/index.json", [])
        if row[0].startswith("field4x-")
    }
    disc = (root / "disc/index.json").is_file()
    for row in maps:
        area = row["area"]
        label = "Area " + area[-3:]
        enemies = ", ".join(row.get("enemies", ()))
        if disc:
            yield [label, f"field?area={area[-3:]}", "Field editor", enemies]
        if area in fields:
            yield [label, f"scenes?scene={area}", "Scene", enemies]
        layers = (
            f"{row['layers']} layers · {row['quads']:,} quads"
            if "layers" in row
            else ""
        )
        yield [label, f"maps?area={area}", "3D maps", layers]


def _effects(root):
    data = _read(root, "spells/index.json", {})
    spells = list(data.get("unassigned", ()))
    for effect in data.get("effects", ()):
        spells.extend(effect["abilities"])
    for row in sorted(spells, key=lambda r: r["id"]):
        if row["name"].strip():
            yield [
                row["name"],
                f"effects?spell={row['id']}",
                "Ability",
                f"#{row['id']:03}",
            ]
    for row in _read(root, "items/index.json", []):
        key = f"{row['category']}/{row['id']}"
        yield [row["name"], f"effects?item={key}", "Item", key]


def _game(root):
    for table in _read(root, "data/index.json", {}).get("tables", ()):
        for row in table["rows"]:
            query = {"table": table["id"]}
            label = table["label"]
            if "area" in row:
                query["area"] = row["area"]
                label += f" · Area {row['area']:03d}"
            query["id"] = row["id"]
            yield [
                row["name"],
                "data?" + urlencode(query),
                "Game data",
                f"{label} · #{row['id']}",
            ]
    for bank in _read(root, "dialogue/index.json", {}).get("banks", ()):
        area = bank["area"]
        messages = bank["messages"]
        count = len(messages)
        detail = f"{count:,} messages" if count != 1 else "1 message"
        if not messages:
            detail = "No prepared dialogue"
        elif not any(row["editable"] for row in messages):
            detail += " · Read only"
        yield [f"Area {area:03d}", f"dialogue?area={area}", "Dialogue", detail]


def _artwork(root, gallery):
    seen = set()
    for row in _read(root, "toggles/index.json", {}).get("records", ()):
        setting = row["setting"]
        if setting not in seen:
            seen.add(setting)
            yield [
                row["label"],
                "scenes?setting=" + quote(setting),
                "Settings",
                setting,
            ]
    for pack in gallery["packs"]:
        if pack["textures"]:
            part = pack["file"].removeprefix("faithful-").removesuffix(".pk4")
            yield [
                part.replace("-", " ").title(),
                f"textures?pack={part}",
                "Pack",
                f"{len(pack['textures']):,} textures",
            ]
    for edition in gallery["editions"]:
        yield [
            edition["label"],
            "textures?edition=" + edition["id"],
            "Edition",
            edition["description"],
        ]
    for asset in _read(root, "bindings/index.json", {}).get("sets", ()):
        yield [
            asset["name"],
            "play?set=" + quote(asset["id"], safe=":"),
            "Build a pack",
            f"{asset['kind']} · {len(asset['keys']):,} draws",
        ]


def _palettes(root):
    data = indexes.swatches(root)
    if not data or not isinstance(data.get("records"), list):
        data = _read(root, "palettes/index.json", {})
    for row in data.get("records", ()):
        if not isinstance(row, dict):
            continue
        key = row.get("id")
        slot = row.get("slot")
        source = row.get("source")
        if not isinstance(key, str) or not re.fullmatch(r"[a-z0-9_]+", key):
            continue
        if type(slot) is not int or slot < 0:
            continue
        if not isinstance(source, str) or not re.fullmatch(
            r"BIN/(?:[A-Za-z0-9_-]+/)*[A-Za-z0-9_-]+\.EMI", source
        ):
            continue
        label = f"{Path(source).stem} · Slot {slot}"
        name = row.get("character")
        if isinstance(name, str) and name and not re.search(r"[/\\:\x00-\x1f]", name):
            label = f"{name} · {label}"
        yield [label, "palettes?id=" + key, "Palette", key]


def _sound(root):
    for cue in _media(root, "music/tracks.json", "const musicCues="):
        yield [
            cue["title"],
            "music?id=" + quote(cue["id"], safe=":"),
            "Music",
            cue["id"],
        ]
    for track in _media(root, "audio/tracks.json", "const studioTracks = "):
        wav = track["wav"]
        if re.fullmatch(r"[\w/-]+\.wav", wav) and not wav.startswith("/"):
            yield [track["title"], "audio?wav=" + wav, "Audio", track["id"]]


def rows(root, gallery):
    yield from _effects(root)
    yield from _characters(gallery["characters"])
    yield from _world(root, gallery["maps"])
    yield from _game(root)
    yield from _artwork(root, gallery)
    yield from _palettes(root)
    yield from _sound(root)


def inventory(root):
    maps = _read(root, "maps/index.json", [])
    if not maps:
        maps = [
            {"area": path.stem.rsplit("_", 1)[-1]}
            for path in sorted(
                (root / "work/t2-prepared/meshes").glob("world*_area???.glb")
            )
        ]
    # Enrich only the current map list. An old gallery may still reference removed areas.
    published = _read(root, "gallery-core.json", {}).get("maps", [])
    enemies = {row["area"]: row["enemies"] for row in published if "enemies" in row}
    for row in maps:
        if row["area"] in enemies:
            row.setdefault("enemies", enemies[row["area"]])
    return {
        "maps": maps,
        "characters": _read(root, "characters.json", {}).get("sheets", {}),
        "packs": _read(root, "editions/faithful/packs/catalog.json", {}).get(
            "packs", []
        ),
        "editions": [EDITION_INFO[e] for e in installed(root)],
    }


def publish(root, gallery):
    commands = list(rows(root, gallery))
    keys = [key for pack in gallery["packs"] for key in pack["textures"]]
    # Keep the full set of texture keys out of the hot command list.
    indexes.write(root / "studio-keys.json", keys)
    indexes.write(root / "studio-index.json", commands)
    return len(commands)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    root = parser.parse_args().root.resolve()
    print(publish(root, inventory(root)), "searchable entries")
