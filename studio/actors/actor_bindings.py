"""Resolve character and animation selections to installed texture keys."""

import re
from collections import Counter, defaultdict

from .character_packs import Catalog, book, read, requests
from .character_sources import visible


def _actors(catalog):
    names = {s["character"] for s in catalog.sheets.values() if s["animations"]}
    slugs = {name: re.sub("[^a-z0-9]+", "-", name.lower()).strip("-") for name in names}
    counts = Counter(slugs.values())
    for name in sorted(names):
        slug = slugs[name]
        # Double hyphens cannot occur in a normalized slug. Disambiguate using
        # the full catalog so installing fewer packs cannot change an actor ID.
        if not slug or counts[slug] > 1:
            slug = f"{slug or 'actor'}--{name.encode().hex()}"
        yield name, f"actor:{slug}"


def _draws(root, catalog, clips):
    # Matching previews can use different cell boundaries, CLUTs or battle STP.
    # Visit every alias for this actor, opening each original sheet just once.
    sheets = defaultdict(list)
    for first, _, aliases in clips:
        for address in aliases:
            folder, index = address.split("#")
            sheets[folder].append((int(index), first))

    for folder, slots in sheets.items():
        source, _, frames = book(root, catalog, folder)
        tags = catalog.sheets[folder]["animations"]
        for index, first in slots:
            tag = tags[index]
            yield first, tag["from"], visible(source, frames, index, tag)


def _motions(root, catalog, clips, keys):
    motions = defaultdict(set)
    steps = {}
    for first, start, draws in _draws(root, catalog, clips):
        selected = motions[first]
        for key, _, _, _, _, frame, _ in draws:
            if key not in keys:
                continue
            if not selected:
                steps[first] = frame - start
            selected.add(key)
    return motions, steps


def _priority(title):
    if title.startswith(("Idle", "Stand")):
        return 0
    return 1 if title.startswith(("Walk", "Bounce", "Run")) else 2


def selections(root, keys):
    """Yield each actor and its canonical motions, restricted to installed draws."""
    if not keys:
        return
    catalog = Catalog(root)
    sheets = read(root / "frames/index.json")
    order = {row["folder"]: i for i, row in enumerate(sheets)}
    for name, actor in _actors(catalog):
        recipe = {"version": 1, "character": name, "edition": "original"}
        clips = list(requests(catalog, recipe))
        motions, steps = _motions(root, catalog, clips, keys)
        if not steps:
            continue
        previews = {}
        ranks = {}
        for address, tag, _ in clips:
            if address not in steps:
                continue
            # Aliases share a timeline. Resolve their visible step relative to
            # the canonical clip even when only an alias has an installed key.
            sheet, index = address.split("#")
            frame = tag["from"] + steps[address]
            previews[address] = {"sheet": sheet, "clip": int(index), "frame": frame}
            ranks[address] = (_priority(tag["name"]), order[sheet], frame)

        owned = set().union(*motions.values())
        yield {
            "id": actor,
            "kind": "Character",
            "name": name,
            "keys": sorted(owned),
            **previews[min(ranks, key=ranks.get)],
        }
        for address, tag, _ in clips:
            if address in previews:
                yield {
                    "id": f"motion:{address}",
                    "kind": "Animation",
                    "name": f"{name} · {tag['name']}",
                    "keys": sorted(motions[address]),
                    **previews[address],
                }
