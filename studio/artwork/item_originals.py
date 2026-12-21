"""Export undimmed USA inventory sprites from the game's own type records and atlas.

UI_ListDrawItemRow calls Item_GetIcon, indexes s_ItemSpriteIds, then calls
UI_IconDraw. The enhanced item key indexes the category and slot, while the
original art is shared across every row that resolves to the same sprite.
"""

import argparse
from pathlib import Path
from typing import NamedTuple

import numpy as np

from .icons import decode, icons, measured, sheet


class Table(NamedTuple):
    address: int
    count: int
    stride: int
    type_offset: int
    types: tuple[int, ...]


# GAME.EMI, first payload. Addresses from engine/game/00/data.c and layouts
# from include/game/item.h and include/game/records.h in the USA decomp.
LOAD_ADDRESS = 0x80195800
SPRITE_IDS = 0x801CD050 - LOAD_ADDRESS
TABLES = (
    Table(0x801C8964, 92, 0x12, 0x0D, (0,)),
    Table(0x801C90DC, 83, 0x18, 0x0E, (1,)),
    Table(0x801C98A4, 68, 0x16, 0x0E, (2, 3, 4)),
    Table(0x801C9E7C, 52, 0x14, 0x0E, (5, 10, 11)),
)
VITAL_COUNT = 16


def sprite_ids(game: bytes) -> dict[str, int]:
    sprites = game[SPRITE_IDS : SPRITE_IDS + 16]
    if sprites != bytes((6, 8, 10, 9, 11, 12, 6, 6, 6, 6, 20, 21, 22, 0, 0, 0)):
        raise ValueError("Expected USA GAME.EMI inventory sprite table")
    result = {}
    for category, table in enumerate(TABLES):
        start = table.address - LOAD_ADDRESS + table.type_offset
        for slot in range(1, table.count):
            kind = game[start + slot * table.stride] & 15
            if kind not in table.types:
                raise ValueError(f"Unexpected item type {kind} for {category}/{slot}")
            result[f"{category}/{slot}"] = sprites[kind]
    # Vital rows use their own label table, but Item_GetIcon falls through
    # to the ordinary item table with the same slot number.
    for slot in range(1, VITAL_COUNT):
        result[f"4/{slot}"] = result[f"0/{slot}"]
    return result


def originals(root: Path, output: Path, *, dumps=()) -> dict[str, str]:
    catalog = root / "work/t1-extracted/catalog"
    slots = sprite_ids((catalog / "code/BIN/ETC/GAME/0.emi0").read_bytes())
    pages = {"FIRST/3": sheet(catalog / "texture/BIN/ETC/FIRST/3.img")}
    palettes = np.fromfile(catalog / "palette/BIN/ETC/FIRST/8.clut", "<u2").reshape(
        16, 16
    )
    rows = {spec.icon: spec for spec in icons() if spec.kind == "row"}
    images = {}
    for sprite in sorted(set(slots.values())):
        key, raw, image = decode(rows[sprite], pages, palettes)
        if not image.getbbox():
            raise ValueError(f"Empty inventory sprite {sprite}")
        for folder in dumps:
            if not measured(key, raw, [folder], {}):
                raise ValueError(f"Missing observed capture {key} in {folder}")
        images[sprite] = image

    paths = {}
    for slot, sprite in slots.items():
        relative = f"original/{slot}.png"
        target = output / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        images[sprite].save(target)
        paths[slot] = relative
    return paths


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument(
        "--dump",
        type=Path,
        action="append",
        default=[],
        help="Require every selected sprite to match this Enhanced render dump",
    )
    args = parser.parse_args()
    paths = originals(args.root, args.output, dumps=args.dump)
    print(
        f"{len(paths)} inventory slots exported, {len(args.dump)} capture sets checked"
    )


if __name__ == "__main__":
    main()
