"""Rasterize the vector masters into matching Enhanced menu and battle texture keys."""

import argparse
import json
import subprocess
from io import BytesIO
from pathlib import Path

from PIL import Image

from ..paths import STUDIO_DIR
from ..processing.reconstruct import edge_colors

ART = STUDIO_DIR / "art"
SCALE = 4


def raster(path):
    data = subprocess.run(
        ["rsvg-convert", "--zoom", str(SCALE), path], check=True, stdout=subprocess.PIPE
    ).stdout
    with Image.open(BytesIO(data), formats=("PNG",)) as image:
        return image.convert("RGBA")


def tile(sheet, x, y, w, h, output=None):
    box = tuple(n * SCALE for n in (x, y, x + w, y + h))
    if box[2] > sheet.width or box[3] > sheet.height:
        raise ValueError(f"Icon outside master at {box}")
    # Isolate each tile before filtering so its neighbors can never leak into its edges.
    return sheet.crop(box).resize(output or (w, h), Image.Resampling.LANCZOS)


def command(master, index, size):
    return tile(master, (index % 7) * 64, (index // 7) * 64, 64, 64, (size, size))


def draw(art, original, row, amount=1.0):
    w, h = (n * 4 for n in original.size)
    base = edge_colors(original).resize((w, h), Image.Resampling.BICUBIC)
    layer = Image.new("RGBA", (w, h))
    kind, i = row["kind"], row["icon"]
    if kind == "row":
        layer = tile(art["rows"], i * 32, 0, 32, 32)
    elif kind == "stat":
        layer = tile(art["stats"], i * 64, 0, 64, 32)
    elif kind == "bar":
        layer = tile(art["stats"], i * 32, 32, w, h)
    elif kind == "glyph":
        layer = tile(art["feedback"], 0, (0, 48, 80)[i], w, h)
    elif kind in ("cell", "wheel"):
        layer = command(art["commands"], i, w)
    elif kind == "expanded":
        # The enlarged draw also samples a four-column strip from the adjacent button.
        layer.paste(command(art["commands"], i, 64), (0, 0))
        layer.paste(command(art["commands"], i + 1, 64), (64, 0))
    elif kind == "atlas":
        layer.paste(command(art["commands"], i, 64), (160, 64))
    else:
        raise ValueError(f"Unknown icon family {kind}")
    if layer.size != base.size or not layer.getbbox():
        raise ValueError(f"Empty or incorrectly sized icon {row['key']}")
    redraw = Image.composite(layer.convert("RGB"), base, layer.getchannel("A"))
    return Image.blend(base, redraw, amount)


def render(source, dest, masters=ART, amount=1.0):
    if not 0 <= amount <= 1:
        raise ValueError("Vector contribution must be in [0, 1]")
    sheets = {
        name: raster(masters / f"{name}.svg")
        for name in ("rows", "commands", "stats", "feedback")
    }
    inputs = []
    for path in ("index.json", "extras.json"):
        inputs.extend(json.loads((source / path).read_text()))
    dest.mkdir(parents=True)
    for row in inputs:
        if row["blank"]:
            continue
        file = f"{row['key']}.png"
        with Image.open(source / "originals" / file) as original:
            image = draw(sheets, original.convert("RGBA"), row, amount)
        image.save(dest / file)
    print(f"Rendered {len(list(dest.glob('*.png')))} editable 4× details in {dest}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="Output of studio icons")
    parser.add_argument("dest", type=Path)
    parser.add_argument("--masters", type=Path, default=ART)
    parser.add_argument("--amount", type=float, default=1.0)
    args = parser.parse_args()
    render(args.source, args.dest, args.masters, args.amount)


if __name__ == "__main__":
    main()
