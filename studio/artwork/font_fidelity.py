"""Reconstruct the native lettering using optically fitted stroke masters."""

import argparse
import json
from functools import lru_cache
from pathlib import Path

import numpy as np
from PIL import Image, ImageFilter

from ..processing.reconstruct import edge_colors
from ..processing.treatment import revamp
from . import typeface
from .letterforms import transform

# Redraw the double-storey g, baseline figures and punctuation on their own grids.
PATHS = {
    "g": [
        (
            (3.45, 3.55),
            (1.5, 3.55, 1.5, 5),
            (1.5, 6.45, 3.45, 6.45),
            (5.4, 6.45, 5.4, 5),
            (5.4, 3.55, 3.45, 3.55),
        ),
        ((4.8, 3.9), (5.55, 2.4)),
        (
            (2, 6),
            (1, 6.95, 2.25, 7.45),
            (4.1, 7.45),
            (6.45, 7.45, 6.45, 8.95),
            (6.45, 10.5, 3.5, 10.5),
            (0.5, 10.5, 0.5, 9),
            (0.5, 7.9, 2, 7.4),
        ),
    ],
    "smallg": [
        (
            (3.5, 1.6),
            (2, 1.6, 2, 2.65),
            (2, 3.65, 3.5, 3.65),
            (5, 3.65, 5, 2.65),
            (5, 1.6, 3.5, 1.6),
        ),
        ((4.25, 1.75), (5.05, 0.2)),
        (
            (3.5, 3.65),
            (1.4, 3.65, 1.4, 5.1),
            (1.4, 6.45, 3.5, 6.45),
            (5.6, 6.45, 5.6, 5.1),
            (5.6, 3.65, 3.5, 3.65),
        ),
    ],
    "smallW": [
        ((1.1, 0), (1.3, 3.8, 2.25, 6.5), (3.5, 2.1), (4.75, 6.5), (5.7, 3.8, 5.9, 0)),
        ((3.5, 0), (3.5, 2.1)),
    ],
    "smallM": [((0.6, 7), (0.6, 0.6), (3.45, 4.35), (6.4, 0.6), (6.4, 7))],
    "smallN": [((1.4, 7), (1.4, 0.55), (5.55, 6.45), (5.55, 0))],
    "smalln": [
        ((1.45, 2), (1.45, 7)),
        ((1.45, 4.8), (3, 2.55, 4, 2.55), (5.45, 2.55, 5.45, 4.55), (5.45, 7)),
    ],
    "smallw": [((0.55, 2), (0.55, 6.4), (3.3, 3.4), (5.9, 6.4), (5.9, 2))],
    "compact1": [((1, 0.5), (2.5, 0.5), (2.5, 4.5)), ((1, 4.5), (4, 4.5))],
    "compact4": [((0.6, 0.2), (0.6, 3.45), (4, 3.45)), ((2.55, 0.2), (2.55, 5))],
    "compact7": [((0, 0.5), (4.35, 0.5), (2.5, 2.2, 2.5, 5))],
    "ascii1": [((1.2, 2.8), (2.95, 1.65), (2.95, 8))],
    "ascii/": [((1.1, 6.8), (6.5, 1.25))],
    "!": [((4.15, 0), (4.15, 8)), ((4.15, 9.95), (4.15, 11))],
    "-": [((1, 6.5), (7, 6.5))],
}


def enlarge(values):
    image = Image.fromarray(values.astype(np.float32))
    return np.asarray(
        image.resize((4 * image.width, 4 * image.height), Image.Resampling.BICUBIC)
    )


def center(values):
    y, x = np.indices(values.shape)
    return (
        np.array([np.sum(values * x), np.sum(values * y)]) / max(values.sum(), 1e-6)
        + 0.5
    )


def bounds(values, reduce):
    window = np.lib.stride_tricks.sliding_window_view(
        np.pad(values, ((1, 1), (1, 1), (0, 0)), mode="edge"), (3, 3), axis=(0, 1)
    )
    return reduce(window, axis=(-1, -2)).repeat(4, 0).repeat(4, 1)


@lru_cache(maxsize=256)
def master(key, size, pixels):
    atlas = np.frombuffer(pixels, dtype=np.uint8).reshape(size[1], size[0], 4)
    visible = atlas[:, :, 3] > 0
    intensity = atlas[:, :, :3].max(axis=2).astype(np.float32)
    shadowless = key.startswith("ascii") or key == "small×"
    base = 0 if shadowless else intensity[visible].min()
    tone = np.where(visible, (intensity - base) / max(intensity.max() - base, 1), 0)
    paths = PATHS.get(key, typeface.STROKES[key])
    width = 1.03
    if key.startswith("small"):
        width = 1.03 if key[-1].islower() or key[-1] in "/×" else 1.15
    elif key.startswith("compact"):
        width = 0.90
    elif key.startswith(("digits", "ascii")):
        width = 1.25
    ink = typeface.rasterize(paths, size, width)
    dx, dy = np.clip(center(tone) - center(ink) / 4, -0.9, 0.9)
    weight = width * np.clip((16 * tone.sum() / ink.sum()) ** 0.8, 0.85, 1.26)
    ink = typeface.rasterize(transform(paths, 1, 1, dx, dy), size, weight)
    # The source supplies the local tone and the drawn curve supplies its edge.
    field = np.clip(enlarge(tone), 0, 1)
    shape = np.clip((0.78 * ink + 0.22 * field - 0.5) * 1.14 + 0.5, 0, 1)
    native = np.clip(enlarge(visible), 0, 1)
    if shadowless:
        silhouette = 0.65 * shape + 0.35 * native > 0.33
    else:
        edge = Image.fromarray(np.uint8(shape * 255)).filter(ImageFilter.MaxFilter(5))
        shadow = Image.new("L", edge.size)
        shadow.paste(edge, (2, 2))
        if key.startswith(("compact", "digits")):
            shadow = edge
        silhouette = (
            0.72 * native
            + 0.28 * np.maximum(np.asarray(edge), np.asarray(shadow)) / 255
            > 0.49
        )
        silhouette |= shape > 0.26
        # No shadow where none of the neighboring palette indices carry it.
        has_shadow = bounds(((intensity == base) & visible)[:, :, None], np.max)[
            :, :, 0
        ]
        silhouette &= has_shadow | (shape > 0.45)
    return shape, silhouette, shadowless


def constrain(source, data, mask):
    """Keep clip boundaries from inheriting unseen ink or losing solid pixels."""
    rgba = np.asarray(source)
    visible = rgba[:, :, 3:] > 0
    rgb = rgba[:, :, :3]
    mask = (mask & bounds(visible, np.max)[:, :, 0]) | bounds(visible, np.min)[:, :, 0]
    lo = bounds(np.where(visible, rgb, 255), np.min)
    hi = bounds(np.where(visible, rgb, 0), np.max)
    image = Image.fromarray(np.uint8(np.clip(data, lo, hi).round()))
    image.putalpha(Image.fromarray(np.uint8(mask) * 255))
    return image


def finish(source, reference, key):
    ink, mask, shadowless = master(key, reference.size, reference.tobytes())
    rgba = np.asarray(source)
    visible = rgba[:, :, 3] > 0
    rgb = rgba[:, :, :3]
    if shadowless:
        padded = np.asarray(edge_colors(source))
        data = np.stack(
            [enlarge(channel) for channel in padded.transpose(2, 0, 1)], axis=2
        )
    else:
        light = np.asarray(reference)[:, :, :3].max(axis=2)
        shades = np.unique(light[visible])
        palette = np.array(
            [rgb[(light == shade) & visible].mean(0) for shade in shades]
        )
        indices = shades[0] + ink * (int(shades[-1]) - int(shades[0]))
        data = np.stack(
            [np.interp(indices, shades, column) for column in palette.T], axis=2
        )
    return constrain(source, data, mask)


def reconstruct(source, info, atlas):
    if info.get("stencil"):
        reference = atlas[tuple(info["shape"][0])]
        return finish(source, reference, info["stencil"]), "master"
    if info["kind"] in {"crop", "shared"}:
        # Draw once at full size. A cropped stroke retains its parent's weight.
        first = None
        for face, char, x, y in info["shape"]:
            key = typeface.template(face, char)
            if not key:
                break
            original = atlas[face, char]
            piece = finish(original, original, key).crop(
                (4 * x, 4 * y, 4 * (x + source.width), 4 * (y + source.height))
            )
            if first is not None and piece.tobytes() != first.tobytes():
                break
            first = piece
        else:
            if first is not None:
                pixels = np.asarray(first)
                return constrain(source, pixels[:, :, :3], pixels[:, :, 3] > 0), "crop"
    # An ambiguous strip or unknown button symbol cannot safely inherit a letter.
    image = revamp(source, "lettering")
    alpha = source.getchannel("A").resize(image.size, Image.Resampling.NEAREST)
    return constrain(source, np.asarray(image), np.asarray(alpha) > 0), "source"


def build(root, output):
    atlas = dict(typeface.cells(root / "work/t2-prepared/ui/fonts"))
    originals = root / "originals"
    rows = json.loads((originals / "textures.json").read_text())
    lettering = [row for row in rows if row["pack"].startswith("faithful-lettering-")]
    if not lettering or not atlas:
        raise ValueError("Missing lettering or font atlas")
    lookup = typeface.matches(
        atlas, {(row["width"], row["height"]) for row in lettering}
    )
    edits = output / "edits"
    (edits / "coverage").mkdir(parents=True)
    records = []
    for row in lettering:
        key = row["id"]
        filename = f"{key}.png"
        with Image.open(originals / row["pack"] / filename) as image:
            source = image.convert("RGBA")
        _, info = typeface.draw(source, atlas, *lookup)
        result, method = reconstruct(source, info, atlas)
        result.convert("RGB").save(edits / filename)
        result.getchannel("A").save(edits / "coverage" / filename)
        records.append(
            {
                "key": key,
                "pack": row["pack"],
                "clut": row["clut"],
                "edited": True,
                "coverage": True,
                "method": method,
                **info,
            }
        )
    (output / "index.json").write_text(json.dumps(records, indent=2))
    return records


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    records = build(args.root, args.output)
    print(len(records), "4× lettering keys written to", args.output)


if __name__ == "__main__":
    main()
