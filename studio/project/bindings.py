"""Publish exact edit selections shared by Mix and the native Play panel."""

import argparse
import json
from collections import Counter, defaultdict
from pathlib import Path

from .. import paths
from ..actors import actor_bindings
from . import map_bindings
from .indexes import publish_catalog
from .mix import catalog


def read(path):
    return json.loads(path.read_bytes())


def spells(root):
    source = root / "spells/draws.json"
    if not source.is_file() or not (root / "spells/index.json").is_file():
        return
    names = {
        str(row["id"]): row["name"]
        for effect in read(root / "spells/index.json")["effects"]
        for row in effect["abilities"]
    }
    for spell, record in read(source)["casts"].items():
        keys = {draw["key"] for bank in record["banks"] for draw in bank["draws"]}
        if keys:
            yield {
                "id": f"spell:{spell}",
                "kind": "Spell",
                "name": f"{names[spell]} · #{spell}",
                "keys": sorted(keys),
            }


def lettering(records):
    # A shared strip can be common to many glyphs. Do not assign those pixels
    # to one named letter when the decoded atlas cannot distinguish them.
    letters = defaultdict(set)
    for record in records:
        shapes = {(face, char) for face, char, *_ in record["shape"]}
        if len(shapes) == 1:
            letters[shapes.pop()].add(record["key"])
    for (face, char), keys in letters.items():
        name = {" ": "Space", "/": "Slash /", "\\": "Backslash"}.get(char, char)
        yield {
            "id": f"letter:{face}-{char.encode().hex()}",
            "kind": "Letter",
            "name": f"{name} · {face.title()}",
            "keys": sorted(keys),
        }


def artwork(validation):
    for folder in ("font-finish", "typeface"):
        file = validation / folder / "index.json"
        if file.is_file():
            yield from lettering(read(file))
            break
    file = validation / "icon-fidelity/index.json"
    if file.is_file():
        for record in read(file)["renders"]:
            kind, number = record["kind"], record["icon"]
            label = record["name"] or "Symbol"
            yield {
                "id": f"icon:{kind}-{number}",
                "kind": "Icon",
                "name": f"{label} · {kind.title()} {number + 1}",
                "keys": [record["key"]],
            }
    file = validation / "portraits/index.json"
    if file.is_file():
        for row in read(file):
            if "menu" in row and "shop" in row:
                yield {
                    "id": f"portrait:{row['id']}",
                    "kind": "Portrait",
                    "name": row["name"],
                    "keys": [row["menu"], row["shop"]],
                }


def selections(root, validation, keys):
    yield from artwork(validation)
    yield from spells(root)
    yield from map_bindings.selections(root, keys)
    if all(
        (root / file).is_file()
        for file in (
            "characters.json",
            "enemy-sources.json",
            "frames/index.json",
            "work/t1-extracted/catalog/assets.jsonl",
        )
    ):
        yield from actor_bindings.selections(root, keys)


def compile_sets(selections, keys):
    """Intern keys once. A reused cell affects every draw with those pixels."""
    data = {}
    seen = defaultdict(Counter)
    used = set()
    for entry in selections:
        selected = keys.intersection(entry["keys"])
        if not selected:
            continue
        name = entry["id"]
        if name in data:
            raise ValueError(f"Duplicate selection {name}")
        used.update(selected)
        seen[entry["kind"]].update(selected)
        data[name] = dict(entry, keys=sorted(selected))

    order = sorted(used)
    indices = {key: i for i, key in enumerate(order)}
    for entry in data.values():
        hits = seen[entry["kind"]]
        entry["shared"] = sum(hits[key] > 1 for key in entry["keys"])
        entry["keys"] = [indices[key] for key in entry["keys"]]
    groups = sorted(
        data.values(), key=lambda row: (row["kind"], row["name"].casefold(), row["id"])
    )
    return {"version": 1, "keys": order, "sets": groups}


def build(root, validation):
    keys = {
        key for row in catalog(root, "faithful").values() for key in row["textures"]
    }
    return compile_sets(selections(root, validation, keys), keys)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path, nargs="?", default=paths.studio_root())
    parser.add_argument("--validation", type=Path, default=Path("build/validation"))
    args = parser.parse_args()
    root = args.root.expanduser().resolve()
    index = build(root, args.validation)
    publish_catalog(root / "bindings", index)
    print(f"{len(index['keys']):,} keys in {len(index['sets']):,} sets")
    for kind, count in sorted(Counter(row["kind"] for row in index["sets"]).items()):
        print(f"{kind} · {count:,}")
