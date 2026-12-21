"""Index project comparisons and refresh the shared Rune editor."""

import argparse
import json
import shutil
from pathlib import Path

from .app import publish_site
from .project import indexes, navigation
from .sources import load_prepared
from .styles import EDITION_INFO, EDITIONS, installed


def load(path):
    return json.loads(path.read_text())


def publish_characters(root, data):
    """Keep clip identities and frame geometry without gallery-only step labels."""
    characters = data.get("characters", {})
    catalog = {
        "characters": characters,
        "spriteEditions": data.get("spriteEditions", []),
        "paletteSheets": data.get("paletteSheets", {}),
        "sheets": [
            [key, title, source, [frame[:6] for frame in frames]]
            for key, title, source, frames in data["sheets"]
            if key in characters
        ],
    }
    indexes.write(root / "gallery-characters.json", catalog)


def publish_web(root, data=None, *, pages=True):
    if data is None and indexes.locate(root / "gallery.json").is_file():
        data = indexes.read(root / "gallery.json", "const data=")
    if data is not None:
        # Browser comparisons need scene variants and map links before the large
        # texture and animation libraries. Keep new metadata opt-in here.
        fields = (
            "sceneReference",
            "editions",
            "sprites",
            "spriteEditions",
            "authored",
            "materials",
            "relief",
            "maps",
            "scenes",
        )
        core = {key: data[key] for key in fields if key in data}
        core.update(
            packs=[],
            sheets=[],
            deferred={
                "textures": bool(data["packs"]),
                "sprites": any(sheet[3] for sheet in data["sheets"]),
            },
        )
        indexes.write(root / "gallery-core.json", core)
        publish_characters(root, data)
    if pages:
        publish_site(root)


def map_index(root, release):
    """Keep enough release metadata to reopen a project on another machine."""
    maps = root / "maps"
    if not maps.exists():
        if not (release / "maps").is_dir():
            return []
        shutil.copytree(release / "maps", maps)
    target = maps / "index.json"
    # A project may have regenerated layers since the original release was imported.
    if target.is_file():
        return load(target)
    source = release / "map-packs.json"
    if source.is_file():
        rows = load(source)
        temp = maps / ".index.json.tmp"
        temp.write_text(json.dumps(rows, separators=(",", ":")))
        temp.replace(target)
        return rows
    return []


def gallery(root, release):
    t2 = root / "work/t2-prepared"
    catalog = load(root / "work/t1-extracted/disc_catalog.json")
    titles = {
        unit["archive"]: unit["title"]
        for group in catalog["groups"]
        for section in group["sections"]
        for unit in section["units"]
    }
    enemies = {}
    for file in sorted((t2 / "data/encounters").glob("*.json")):
        enemies[file.stem.split("_")[-1]] = sorted(
            {
                f"{e['name']} #{e['enemy_id']}"
                for e in load(file)["enemies"]
                if e["name"].strip()
            }
        )
    sheets = []
    for row in load_prepared(t2, "sprites")["sprites"]:
        name = f"{row['bank']}-s{row['section']}"
        sheet = load(root / "frames" / name / "frames.json")
        frames = [
            [f["file"], *f["offset"], *f["size"], f["duration"], f["name"]]
            for f in sheet["frames"]
        ]
        sheets.append(
            [
                name,
                titles.get(row["source"], row["source"]),
                Path(row["frames_dir"]).relative_to(root.absolute()).as_posix(),
                frames,
            ]
        )
    maps = map_index(root, release)
    for row in maps:
        area = row["area"]
        row["original"] = str(
            next((t2 / "meshes").glob(f"*_{area}.glb")).relative_to(root)
        )
        row["enemies"] = enemies.get(area, [])
        for folder in ("materials", "relief"):
            row[folder] = (root / folder / f"{area}.glb").is_file()
    masks = root / "brightmaps/index.json"
    banks = {sheet[0] for sheet in sheets}
    sprites = [
        e
        for e in EDITIONS
        if e == "bicubic"
        or (
            (root / "sprite-editions" / e / "manifest.json").is_file()
            and all((root / "sprite-editions" / e / bank).is_dir() for bank in banks)
        )
    ]
    names = root / "characters.json"
    links = root / "palettes/sheets.json"
    scene_index = root / "scenes/index.json"
    scenes = load(scene_index) if scene_index.is_file() else []
    data = {
        "sceneReference": "original"
        if any(r[0] == "original" and r[7] == r[8] for r in scenes)
        else "native",
        "editions": [EDITION_INFO[e] for e in installed(root)],
        "sprites": sprites,
        "spriteEditions": [EDITION_INFO[e] for e in sprites],
        "paletteSheets": load(links)
        if links.is_file() and (root / "palettes/index.json").is_file()
        else {},
        "characters": load(names)["sheets"] if names.is_file() else {},
        "illustratedItems": (root / "scenes/items/b-61320.png").is_file(),
        "authored": [
            p.stem
            for p in sorted((root / "editions/faithful/brightmaps").glob("*.png"))
        ],
        "masks": {r["key"]: r["png"] for r in load(masks)["masks"]}
        if masks.exists()
        else {},
        "coverage": {
            e: sorted(
                p.stem for p in (root / "editions" / e / "coverage").glob("*.png")
            )
            for e in installed(root)
        },
        "materials": bool(maps) and all(row["materials"] for row in maps),
        "relief": bool(maps) and all(row["relief"] for row in maps),
        "maps": maps,
        "scenes": scenes,
        "sheets": sheets,
        "packs": load(root / "editions/faithful/packs/catalog.json")["packs"],
    }
    indexes.write(root / "gallery.json", data)
    navigation.publish(root, data)
    publish_web(root, data, pages=False)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("release", type=Path, nargs="?", default=Path("build/base"))
    parser.add_argument(
        "--web-only",
        action="store_true",
        help="Build the Rune web editor from the existing catalogs",
    )
    args = parser.parse_args()
    if args.web_only:
        publish_web(args.root.resolve())
    else:
        gallery(args.root.resolve(), args.release)


if __name__ == "__main__":
    main()
