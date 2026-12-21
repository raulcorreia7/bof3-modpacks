"""Resolve drawable terrain to installed Enhanced keys without baking maps."""

import json
from collections import defaultdict

from terrain_faithful import rgba

from ..artwork import palettes
from ..materials import read_map
from ..sources import dimensions
from . import base


def _bounds(rectangles):
    # The viewer picks individual quad bounds. Enhanced may instead draw the
    # whole 64×32 cell when all four UVs lie inside it (terrain_faithful.layer).
    crops = set(rectangles)
    for x, y, right, bottom in rectangles:
        u, v = x // 64 * 64, y // 32 * 32
        if right <= u + 64 and bottom <= v + 32:
            crops.add((u, v, u + 64, v + 32))
    return crops


def _tiles(mesh, sheet):
    doc, binary = read_map(mesh)
    for image, rectangles in base.map_rectangles(doc, binary).items():
        binding = doc["images"][image]["extras"]["bof3"]
        page, top = binding["page"]
        left, clut = binding["clut"]
        offset = (page - 320) * 2
        if top != 256 or left or offset < 0 or offset + 256 > sheet.shape[1]:
            raise ValueError(f"Invalid terrain binding in {mesh}")
        for x, y, right, bottom in _bounds(rectangles):
            tile = sheet[y:bottom, offset + x : offset + right]
            yield (clut - 483) * 256, tile, mesh.stem


def selections(root, keys):
    """Yield every matching area, including shared draws in each owning area."""
    catalog = root / "work/t1-extracted/catalog"
    meshes = root / "work/t2-prepared/meshes"
    originals = root / "originals/textures.json"
    if not keys or not meshes.is_dir() or not originals.is_file():
        return
    if not (catalog / "assets.jsonl").is_file():
        return

    hashes = {
        (row["width"], row["height"], row["source_sha256"]): row["id"]
        for row in json.loads(originals.read_bytes())
        if row["id"] in keys and dimensions(row["id"]) == (row["width"], row["height"])
    }
    if not hashes:
        return

    areas = defaultdict(set)
    for name, entries in base.map_uploads(catalog).items():
        mesh = meshes / f"{name}.glb"
        if not mesh.is_file() or not {"texture", "palette"} <= entries.keys():
            continue
        sheet, colors = base.map_data(catalog, entries)
        # GLB previews can mask unused pixels in larger cells. Use the complete
        # upload with its original blend bits for the dimensioned digest check.
        lut = rgba(colors).reshape(-1, 4)
        number = name.rsplit("_area", 1)[-1]
        for key, *_ in palettes.matches_for(lut, _tiles(mesh, sheet), hashes):
            areas[number].add(key)

    for number, matches in sorted(areas.items()):
        yield {
            "id": f"area:{number}",
            "kind": "Map",
            "name": f"Area {number}",
            "keys": sorted(matches),
        }
