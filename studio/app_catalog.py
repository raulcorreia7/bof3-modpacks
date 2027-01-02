"""Publish only the project metadata Rune Web needs to browse installed assets."""

import json
import re
from pathlib import Path

from . import showcase
from .project import indexes
from .project.config import load
from .styles import EDITIONS

RENDER_KEY = re.compile(r"[1-9][0-9]*x[1-9][0-9]*-[0-9a-f]{16}")
PACK = re.compile(r"faithful-[a-z0-9_-]+")
SHEET = re.compile(r"[a-z0-9_]+-s[0-9]+")
# Some in-game clip names contain a spaced slash, e.g. "Upper / core · 00".
LABEL = re.compile(r"[\w ·'(),!?+-]+(?: / [\w ·'(),!?+-]+)*")
FIXED = (
    "disc/index.json",
    "studio-index.json",
    "enemy-sources.json",
    "catalog/inventory.csv",
    "catalog/capcom30.webm",
    "gallery-core.json",
    "gallery-core.js",
    "palettes/sheets.json",
    "palettes/spells.json",
    "work/t2-prepared/audio/catalog.json",
    "characters.json",
    "duplicates/index.json",
    "maps/index.json",
    "scenes/index.json",
    "items/index.json",
    "casts/index.json",
    "spells/index.json",
    "spells/draws.json",
    "audio/tracks.json",
    "audio/tracks.js",
    "music/tracks.json",
    "music/tracks.js",
    "listening/index.json",
    "listening/index.js",
    "movies/index.json",
    "palettes/index.json",
    "palettes/swatches.json",
    "bindings/index.js",
    "toggles/index.json",
    "workflows/metrics.json",
    "draw-stream/index.json",
    "addons/faithful-items.zip",
    "addons/faithful-items.pk4",
    "addons/illustrated-items.zip",
    "addons/illustrated-items.pk4",
    "movies/faithful.zip",
    "movies/faithful.pk4",
    "movies/detail.zip",
    "movies/detail.pk4",
    "movies/anime.zip",
    "movies/anime.pk4",
    "audio/packs/banks/banks.zip",
    "audio/packs/banks/banks.pk4",
)


def _local(root, relative):
    path = root
    for part in Path(relative).parts:
        path /= part
        if path.is_symlink():
            return False
    return True


def _index(root, name):
    if not _local(root, name) or not (root / name).is_file():
        return []
    return json.loads((root / name).read_bytes())


def _write(output, name, data):
    if not _local(output, name):
        raise ValueError("Catalog destination contains a link")
    path = output / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(
        json.dumps(data, ensure_ascii=False, separators=(",", ":")), encoding="utf-8"
    )


def _textures(root):
    for row in _index(root, "originals/textures.json"):
        key, pack = row["id"], row["pack"]
        if not RENDER_KEY.fullmatch(key) or not PACK.fullmatch(pack):
            raise ValueError("Invalid catalog texture identifier")
        width, height = row["width"], row["height"]
        if (
            type(width) is not int
            or type(height) is not int
            or not key.startswith(f"{width}x{height}-")
        ):
            raise ValueError("Invalid catalog texture dimensions")
        yield {"id": key, "width": width, "height": height, "pack": pack}


def _number(value):
    if type(value) is not int or value < 0:
        raise ValueError("Expected a nonnegative frame number")
    return value


def _label(row, fallback):
    name = row.get("name")
    return name if isinstance(name, str) and LABEL.fullmatch(name) else fallback


def _frame(row, index):
    if not re.fullmatch(r"[0-9]+\.png", row["file"]):
        raise ValueError("Invalid sprite frame filename")
    x, y = row["offset"]
    w, h = row["size"]
    return {
        "file": row["file"],
        "offset": [_number(x), _number(y)],
        "size": [_number(w), _number(h)],
        "duration": _number(row["duration"]),
        "name": _label(row, f"Frame {index}"),
    }


def _tag(row, index):
    tag = {
        "name": _label(row, f"Animation {index}"),
        "from": _number(row["from"]),
        "to": _number(row["to"]),
    }
    if row.get("direction") in ("forward", "reverse", "pingpong", "pingpong_reverse"):
        tag["direction"] = row["direction"]
    if re.fullmatch("#[0-9a-fA-F]{8}", row.get("color", "")):
        tag["color"] = row["color"]
    for field in ("loopFrom", "scene"):
        if field in row:
            tag[field] = _number(row[field])
    if "slots" in row:
        tag["slots"] = [_number(slot) for slot in row["slots"]]
    return tag


def _frames(root, output):
    banks = []
    for row in _index(root, "frames/index.json"):
        folder = row["folder"]
        if not SHEET.fullmatch(folder):
            raise ValueError("Invalid sprite bank folder")
        name = f"frames/{folder}/frames.json"
        if not _local(root, name) or not (root / name).is_file():
            continue
        sheet = json.loads((root / name).read_bytes())
        key = "sprite:" + folder.replace("-", ":")
        if row["id"] != key or sheet["id"] != key:
            raise ValueError("Sprite bank identifiers disagree")
        frames = [_frame(r, i) for i, r in enumerate(sheet["frames"])]
        tags = [_tag(t, i) for i, t in enumerate(sheet["tags"])]
        _write(
            output,
            name,
            {
                "id": key,
                "scale": _number(sheet["scale"]),
                "frames": frames,
                "tags": tags,
            },
        )
        banks.append(
            {
                "id": key,
                "folder": folder,
                "count": len(frames),
                "unique": _number(row["unique"]),
            }
        )
    _write(output, "frames/index.json", banks)
    return {bank["folder"] for bank in banks}


def _names(root, folder, pattern):
    directory = root / folder
    if not _local(root, folder) or not directory.is_dir():
        return
    for path in directory.iterdir():
        if pattern.fullmatch(path.name) and not path.is_symlink() and path.is_file():
            yield path.name


def _published_indexes(root, output):
    for folder in indexes.CATALOGS:
        name = f"{folder}/index.json"
        data = indexes.published(root / folder)
        if data is None:
            continue
        if not _local(output, name):
            raise ValueError("Catalog destination contains a link")
        (output / folder).mkdir(parents=True, exist_ok=True)
        (output / name).write_bytes(data)
        yield name


def _presence(root, textures, sheets, published):
    files = {path for path in FIXED if _local(root, path) and (root / path).is_file()}
    if "palettes/swatches.json" in files and indexes.swatches(root) is None:
        files.remove("palettes/swatches.json")
    files.update(published)
    files.update(showcase.resources(root))
    for folder, pattern in (
        ("work/t2-prepared/meshes", r"world[0-9]+_area[0-9]{3}\.glb"),
        ("materials", r"area[0-9]{3}\.glb"),
        ("relief", r"area[0-9]{3}\.glb"),
    ):
        files.update(
            f"{folder}/{name}" for name in _names(root, folder, re.compile(pattern))
        )
    folder = root / "maps"
    if folder.is_dir() and not folder.is_symlink():
        for area in folder.iterdir():
            if not re.fullmatch("area[0-9]{3}", area.name):
                continue
            path = area / f"{area.name}.glb"
            if not area.is_symlink() and path.is_file() and not path.is_symlink():
                files.add(path.relative_to(root).as_posix())
    if textures:
        files.add("originals/textures.json")
    if sheets:
        files.add("frames/index.json")
    dirs = {f"frames/{sheet}" for sheet in sheets}
    masks = re.compile(r"[0-9]+x[0-9]+-[0-9a-f]{16}\.png")
    owners = {row["id"] + ".png": row["pack"] for row in textures}
    for pack in set(owners.values()):
        folder = f"brightmaps/{pack}"
        files.update(
            f"{folder}/{name}"
            for name in _names(root, folder, masks)
            if owners.get(name) == pack
        )
    for edition in EDITIONS:
        catalog = f"editions/{edition}/packs/catalog.json"
        if _local(root, catalog) and (root / catalog).is_file():
            files.add(catalog)
        for layer in ("coverage", "brightmaps"):
            folder = f"editions/{edition}/{layer}"
            files.update(
                f"{folder}/{name}"
                for name in _names(root, folder, masks)
                if name in owners
            )
        folder = f"sprite-editions/{edition}"
        if _local(root, folder) and (root / folder).is_dir():
            dirs.add(folder)
            dirs.update(
                f"{folder}/{p.name}"
                for p in (root / folder).iterdir()
                if p.name in sheets and not p.is_symlink() and p.is_dir()
            )
    for folder in ("audio/packs/xa", "audio/packs/banks/by-bank"):
        names = _names(root, folder, re.compile(r"[a-z0-9_-]+\.(?:zip|pk4)"))
        files.update(f"{folder}/{name}" for name in names)
    manifest = {"files": sorted(files), "dirs": sorted(dirs)}
    if data := load(root):
        manifest["project"] = {key: data[key] for key in ("id", "name")}
    return manifest


def publish(root: Path, output: Path) -> None:
    """Build a compact read-only catalog in the caller's separate staging directory."""
    if root.resolve() == output.resolve() or output.is_symlink():
        raise ValueError("Use a separate catalog directory")
    textures = list(_textures(root))
    _write(output, "originals/textures.json", textures)
    sheets = _frames(root, output)
    indexes = _published_indexes(root, output)
    _write(output, "files.json", _presence(root, textures, sheets, indexes))
