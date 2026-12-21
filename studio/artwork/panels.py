"""Repaint embedded party statistics and labels over a selected 4× edition."""

import argparse
import json
import subprocess
from io import BytesIO
from pathlib import Path
from zipfile import ZipFile

from PIL import Image, ImageFilter

from ..paths import STUDIO_DIR
from ..styles import EDITIONS, edition_root
from ..textures import index_packs

# Rectangles in panels.svg, already at 4×. The L1 label spans two draw calls.
REGIONS = {
    "EXP": (0, 0, 56, 28),
    "LV": (56, 0, 112, 32),
    "HP": (112, 0, 168, 32),
    "AP": (168, 0, 224, 32),
    "TIME": (0, 32, 92, 64),
    "NAME": (96, 32, 192, 64),
    "L1": (192, 32, 224, 52),
    "L1 active": (96, 64, 128, 84),
    "L1 baseline": (192, 52, 224, 64),
    "R1": (224, 32, 256, 64),
    "1": (0, 64, 32, 96),
    "2": (32, 64, 64, 96),
    "3": (64, 64, 96, 96),
}

# Exact Enhanced draw keys and native destination coordinates in each texture.
PANELS = {
    "24x40-c963230e9586eeaf": [
        ("EXP", 5, 0),
        ("LV", 5, 7),
        ("HP", 5, 15),
        ("AP", 5, 23),
    ],
    "32x16-c65a2f54087492bb": [("TIME", 4, 6)],
    "48x40-7a6bfc0496e8604c": [("LV", 12, 8), ("TIME", 12, 21)],
    "24x8-222564d281ffa6fe": [("NAME", 0, 0)],
    "16x24-ea464bc8557a51b6": [("L1", 1, 19)],
    "16x24-16c0f4b814ed4faa": [("L1 active", 1, 19)],
    "16x16-55f5e9d19f480bac": [("L1 baseline", 1, 0)],
    "16x24-85bb9efb0f6c0408": [("R1", 1, 8)],
    "8x8-5905d7f7d45f97cc": [("1", 0, 0)],
    "8x8-2bb97c7e019e0807": [("2", 0, 0)],
    "8x8-5c4c1e7c3f179b11": [("3", 0, 0)],
}


def paint(image, source, atlas, label, x, y):
    glyph = atlas.crop(REGIONS[label])
    area = x, y, x + glyph.width // 4, y + glyph.height // 4
    coverage = source.crop(area)
    editable = coverage.getchannel("A")
    if label.isdigit():
        # The number is the entire draw. Enhanced restores coverage at runtime.
        result = Image.new("RGB", glyph.size, "#212921")
    else:
        rect = tuple(i * 4 for i in area)
        result = image.crop(rect)
        # Clear only original ink plus its immediate antialiased edge. The frame,
        # corner details, inactive arrows and the transparent holes are separate.
        ink = Image.new("L", coverage.size)
        # Limit the stroke and its shadow to the source ink and charcoal outline.
        editable.putdata(
            [
                a if r > 180 or (r, g, b) in {(115, 49, 90), (33, 24, 33)} else 0
                for r, g, b, a in coverage.get_flattened_data()
            ]
        )
        ink.putdata(
            [
                255 if r > 180 or (r, g, b) == (115, 49, 90) else 0
                for r, g, b, a in coverage.get_flattened_data()
            ]
        )
        mask = ink.resize(glyph.size, Image.Resampling.NEAREST).filter(
            ImageFilter.MaxFilter(5)
        )
        result.paste("#211821", (0, 0, *glyph.size), mask)
    result.paste(glyph, (0, 0), glyph)
    image.paste(
        result,
        (x * 4, y * 4),
        editable.resize(glyph.size, Image.Resampling.NEAREST),
    )


def build(root, output, edition="rework"):
    svg = (STUDIO_DIR / "art") / "panels.svg"
    data = subprocess.run(["rsvg-convert", svg], capture_output=True, check=True).stdout
    atlas = Image.open(BytesIO(data)).convert("RGBA")
    owners = index_packs(edition_root(root, edition) / "packs")
    originals = {
        r["id"]: r["pack"]
        for r in json.loads((root / "originals/textures.json").read_text())
    }
    edits = output / "edits"
    edits.mkdir(parents=True, exist_ok=True)
    records = []
    for key, placements in PANELS.items():
        name = f"{key}.png"
        with ZipFile(owners[key]) as pack:
            image = Image.open(BytesIO(pack.read("media/render/" + name))).convert(
                "RGB"
            )
        with Image.open(root / "originals" / originals[key] / name) as original:
            source = original.convert("RGBA")
        if image.size != tuple(n * 4 for n in source.size):
            raise ValueError(f"Incorrect scale for {key}")
        for placement in placements:
            paint(image, source, atlas, *placement)
        image.save(edits / name)
        records.append(
            {
                "key": key,
                "pack": originals[key],
                "layers": placements,
                "edition": edition,
            }
        )
    (output / "index.json").write_text(json.dumps(records, indent=2) + "\n")
    return records


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--edition", choices=EDITIONS, default="rework")
    args = parser.parse_args()
    print(len(build(args.root, args.output, args.edition)), "panel textures")


if __name__ == "__main__":
    main()
