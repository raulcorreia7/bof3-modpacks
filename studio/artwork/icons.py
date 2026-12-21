"""Decode USA UI icons and compare their exact STP-bearing render keys to captures."""

import argparse
import json
from pathlib import Path
from typing import NamedTuple

import numpy as np
from PIL import Image

from terrain_faithful import rgba
from texture_pack import capture_key

from ..sources import load_sources

PAGES = {"FIRST/3": (960, 0), "START/3": (896, 256), "FIRST/6": (256, 256)}
COMMANDS = ("Attack", "Ability", "Item", "Examine", "Defend", "Auto", "Escape")
ROWS = [
    "flame",
    "ice",
    "lightning",
    "wind",
    "earth",
    "star",
    "item",
    "cross",
    "weapon",
    "helm",
    "shield",
    "armor",
    "accessory",
    "flask",
    "skull",
    "orb",
    "spiral",
    "star",
    "up",
    "down",
    "lure",
    "rod",
    "fish",
]
CELL_CLUT = (8, 9, 8, 9, 8, 8, 8, 8, 8, 9, 9, 9, 8, 8, 9, 9, 8, 9, 9, 9, 9)


class Icon(NamedTuple):
    kind: str
    icon: int
    name: str
    rect: tuple[int, int, int, int]
    palette: int
    source: str = "FIRST/3"


def icons():
    for i, name in enumerate(ROWS):
        yield Icon(
            "row", i, name, (56 + 8 * i, 248, 8, 8), 14 if i in (1, 3, 15) else 12
        )
    tabs = {
        0: "equipment",
        1: "skill",
        2: "item",
        8: "stats",
        9: "camp",
        10: "party",
        19: "config",
        20: "save",
    }
    for i, clut in enumerate(CELL_CLUT):
        x, y = (56 + 16 * i, 232) if i < 12 else (120 + 16 * (i - 12), 208)
        if i == 20:
            x, y = 168, 240
        yield Icon(
            "cell",
            i,
            tabs.get(i, COMMANDS[i] if i < 5 else ""),
            (x, y, 16, 16),
            clut,
            "FIRST/3" if i < 12 else "START/3",
        )
    for i, name in enumerate(COMMANDS):
        yield Icon("wheel", i, name, (24 * i, 0, 24, 24), CELL_CLUT[i], "FIRST/6")
    for i, name in enumerate(
        ("HP", "AP", "blank", "LV", "EXP", "Next", "bar", "blank")
    ):
        yield Icon("stat", i, name, (16 * i, 216, 16, 8), 0)
    for i, size in enumerate((8, 7)):
        for j, (x, clut, name) in enumerate(
            ((144, 14, "Party"), (128, 11, "Enemy"), (152, 11, "Cap"))
        ):
            yield Icon("bar", i * 3 + j, name, (x, 216, size, size), clut)
    for i, name in enumerate(COMMANDS[:5]):
        yield Icon("expanded", i, name, (56 + 16 * i, 232, 20, 17), CELL_CLUT[i])


EXTRAS = (
    Icon("atlas", 20, "save atlas", (128, 224, 128, 32), 9, "START/3"),
    Icon("glyph", 0, "", (204, 156, 24, 12), 2),
    Icon("glyph", 1, "", (104, 208, 24, 8), 0),
    Icon("glyph", 2, "", (152, 208, 24, 8), 6),
)


def sheet(path):
    # Two 32-word uploads per strip, four little-endian palette indices per word.
    raw = np.fromfile(path, dtype=np.uint8)
    indices = np.stack((raw & 15, raw >> 4), axis=1)
    return indices.reshape(8, 2, 32, 128).transpose(0, 2, 1, 3).reshape(256, 256)


def decode(spec, pages, palettes):
    x, y, w, h = spec.rect
    indices = pages[spec.source][y : y + h, x : x + w]
    if indices.shape != (h, w):
        raise ValueError(f"Outside texture page: {spec}")
    words = palettes[spec.palette][indices]
    pixels = rgba(words)
    raw = pixels.tobytes()
    key = capture_key(w, h, raw)
    # PNG coverage is independent of the PS1 blend bit in the capture.
    pixels[:, :, 3] = (words != 0) * 255
    return key, raw, Image.fromarray(pixels)


def measured(key, raw, dumps, indexed):
    paths = [folder / f"{key}.bin" for folder in dumps]
    if key in indexed:
        paths.append(Path(indexed[key]))
    observed = False
    for path in paths:
        if not path.is_file():
            continue
        if path.read_bytes() != raw:
            raise ValueError(f"Capture mismatch: {path}")
        meta = json.loads(path.with_suffix(".json").read_text())
        if meta["id"] != key:
            raise ValueError(f"Unexpected capture id: {path}")
        observed |= meta.get("observed", True)
    return observed


def export(root, output, dumps=()):
    catalog = root / "work/t1-extracted/catalog"
    pages = {src: sheet(catalog / f"texture/BIN/ETC/{src}.img") for src in PAGES}
    palettes = np.fromfile(catalog / "palette/BIN/ETC/FIRST/8.clut", "<u2").reshape(
        16, 16
    )
    records = root / "originals/textures.json"
    owners = {}
    if records.exists():
        owners = {r["id"]: r["pack"] for r in json.loads(records.read_text())}
    sources = root / "sources.json"
    indexed = load_sources(sources) if sources.exists() else {}
    output.mkdir(parents=True)
    originals = output / "originals"
    captures = output / "captures"
    originals.mkdir()
    captures.mkdir()
    (output / "palettes.json").write_text(
        json.dumps(
            {hex(0x7800 + i): p.tolist() for i, p in enumerate(palettes)}, indent=2
        )
    )
    rows = []
    for spec in (*icons(), *EXTRAS):
        key, raw, image = decode(spec, pages, palettes)
        observed = measured(key, raw, dumps, indexed)
        pack = owners.get(key, "")
        if pack:
            with Image.open(root / "originals" / pack / f"{key}.png") as original:
                if (
                    original.size != image.size
                    or original.convert("RGBA").tobytes() != image.tobytes()
                ):
                    raise ValueError(f"Original mismatch: {key}")
        image.save(originals / f"{key}.png")
        x, y, w, h = spec.rect
        px, py = PAGES[spec.source]
        clut = 0x7800 + spec.palette
        if not pack and image.getbbox():
            meta = {
                "id": key,
                "width": w,
                "height": h,
                "page_x": px,
                "page_y": py,
                "bpp": 0,
                "clut": clut,
                "observed": observed,
            }
            (captures / f"{key}.bin").write_bytes(raw)
            (captures / f"{key}.json").write_text(json.dumps(meta))
        rows.append(
            {
                "kind": spec.kind,
                "icon": spec.icon,
                "name": spec.name,
                "key": key,
                "observed": observed,
                "pack": pack,
                "rect": spec.rect,
                "source": spec.source,
                "clut": hex(clut),
                "runtime_uv": [x, 224 if spec.kind == "wheel" else y],
                "blank": image.getbbox() is None,
            }
        )
    (output / "extras.json").write_text(json.dumps(rows[-len(EXTRAS) :], indent=2))
    rows = rows[: -len(EXTRAS)]
    (output / "index.json").write_text(json.dumps(rows, indent=2))
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--dump", action="append", default=[], type=Path)
    args = parser.parse_args()
    for path in args.dump:
        if not path.is_dir():
            parser.error(f"No capture directory at {path}")
    rows = export(args.root, args.output, args.dump)
    print(
        len(rows),
        "records,",
        sum(r["observed"] for r in rows),
        "observed,",
        len(list((args.output / "captures").glob("*.bin"))),
        "new keys",
    )


if __name__ == "__main__":
    main()
