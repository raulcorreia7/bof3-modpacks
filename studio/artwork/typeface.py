"""Rebuild identified font draws from the extracted glyphs and their in-game shades."""

import argparse
import json
from collections import defaultdict
from functools import lru_cache
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

from .letterforms import LINING, variants

# Message cells are 8×12. A pair extends a line, four numbers specify the
# control point and endpoint of a quadratic curve. Each tuple starts a stroke.
STROKES = {
    # The status panel uses the outlined 8×8 digits, separate from message cells.
    "digits0": [
        (
            (3.5, 1.5),
            (1.6, 1.5, 1.6, 3),
            (1.6, 5),
            (1.6, 6.5, 3.5, 6.5),
            (5.4, 6.5, 5.4, 5),
            (5.4, 3),
            (5.4, 1.5, 3.5, 1.5),
        )
    ],
    "digits1": [((2.1, 1.6), (4, 1.6), (4, 6.4)), ((2, 6.4), (6, 6.4))],
    "digits2": [
        (
            (1.6, 3.3),
            (1.6, 1.5, 3.4, 1.5),
            (5.2, 1.5, 5.2, 2.9),
            (5.2, 3.7, 3.6, 4.6),
            (1.6, 5.6, 1.6, 6.4),
            (6, 6.4),
        )
    ],
    "digits3": [
        (
            (1, 1.5),
            (5.5, 1.5),
            (3, 3.7),
            (5.5, 3.5, 5.5, 5.1),
            (5.5, 6.5, 3.5, 6.5),
            (1.5, 6.5, 1.5, 5.1),
        )
    ],
    "digits4": [((4.6, 7), (4.6, 1.3), (1.4, 5.3), (7, 5.3))],
    "digits5": [
        (
            (5.7, 1.5),
            (1.6, 1.5),
            (1.6, 3.5),
            (3.8, 3.5),
            (5.4, 3.5, 5.4, 5),
            (5.4, 6.5, 3.8, 6.5),
            (1, 6.5),
        )
    ],
    "digits6": [
        (
            (5.6, 1.6),
            (3.3, 1.6),
            (1.6, 1.6, 1.6, 3.5),
            (1.6, 5),
            (1.6, 6.5, 3.5, 6.5),
            (5.4, 6.5, 5.4, 5),
            (5.4, 3.5, 3.5, 3.5),
            (1.6, 3.5),
        )
    ],
    "digits7": [((1, 1.5), (5.5, 1.5), (3.7, 3.6, 3.7, 7))],
    "digits8": [
        (
            (3.5, 3.9),
            (1.6, 3.9, 1.6, 2.7),
            (1.6, 1.5, 3.5, 1.5),
            (5.4, 1.5, 5.4, 2.7),
            (5.4, 3.9, 3.5, 3.9),
            (1.6, 3.9, 1.6, 5.2),
            (1.6, 6.5, 3.5, 6.5),
            (5.4, 6.5, 5.4, 5.2),
            (5.4, 3.9, 3.5, 3.9),
        )
    ],
    "digits9": [
        (
            (1.3, 6.4),
            (3.7, 6.4),
            (5.4, 6.4, 5.4, 4.5),
            (5.4, 3),
            (5.4, 1.5, 3.5, 1.5),
            (1.6, 1.5, 1.6, 3),
            (1.6, 4.5, 3.5, 4.5),
            (5.4, 4.5),
        )
    ],
    "A": [((0.5, 11), (0.5, 7, 3.5, 0.3), (6.5, 7, 6.5, 11)), ((0.5, 7.5), (6.5, 7.5))],
    "B": [
        (
            (0.5, 0.5),
            (0.5, 10.5),
            (4, 10.5),
            (6.5, 10.5, 6.5, 8),
            (6.5, 5.5, 4, 5.5),
            (0.5, 5.5),
        ),
        ((0.5, 0.5), (4, 0.5), (6.5, 0.5, 6.5, 3), (6.5, 5.5, 4, 5.5)),
    ],
    "C": [
        (
            (6.5, 4),
            (6.5, 0.5, 3.5, 0.5),
            (0.5, 0.5, 0.5, 4),
            (0.5, 7),
            (0.5, 10.5, 3.5, 10.5),
            (6.5, 10.5, 6.5, 7),
        )
    ],
    "D": [
        (
            (0.5, 0.5),
            (0.5, 10.5),
            (3, 10.5),
            (6.5, 10.5, 6.5, 6.5),
            (6.5, 4.5),
            (6.5, 0.5, 3, 0.5),
            (0.5, 0.5),
        )
    ],
    "E": [((7, 0.5), (0.5, 0.5), (0.5, 10.5), (7, 10.5)), ((0.5, 5.5), (6, 5.5))],
    "F": [((7, 0.5), (0.5, 0.5), (0.5, 11)), ((0.5, 5.5), (5, 5.5))],
    "G": [
        (
            (6.5, 4),
            (6.5, 0.5, 3.5, 0.5),
            (0.5, 0.5, 0.5, 4),
            (0.5, 7),
            (0.5, 10.5, 3.5, 10.5),
            (6.5, 10.5, 6.5, 6.5),
            (3, 6.5),
        )
    ],
    "H": [((0.5, 0), (0.5, 11)), ((6.5, 0), (6.5, 11)), ((0.5, 5.5), (6.5, 5.5))],
    "I": [((2, 0.5), (5, 0.5)), ((3.5, 0.5), (3.5, 10.5)), ((2, 10.5), (5, 10.5))],
    "J": [((6.5, 0), (6.5, 7), (6.5, 10.5, 3.5, 10.5), (0.5, 10.5, 0.5, 7))],
    "K": [
        ((1.5, 0), (1.5, 11)),
        ((1.5, 5), (6.7, 0.3)),
        ((3.1, 3.8), (5.4, 6, 6.5, 11)),
    ],
    "L": [((0.5, 0), (0.5, 10.5), (7, 10.5))],
    "M": [((0.5, 11), (0.5, 0.5), (3.5, 6.4), (6.5, 0.5), (6.5, 11))],
    "N": [((0.5, 11), (0.5, 0.5), (6.5, 10.5), (6.5, 0))],
    "P": [
        (
            (0.5, 11),
            (0.5, 0.5),
            (4.5, 0.5),
            (6.5, 0.5, 6.5, 3),
            (6.5, 5.5, 4.5, 5.5),
            (0.5, 5.5),
        )
    ],
    "Q": [
        (
            (3.5, 0.5),
            (0.5, 0.5, 0.5, 4),
            (0.5, 7),
            (0.5, 10.5, 3.5, 10.5),
            (6.5, 10.5, 6.5, 7),
            (6.5, 4),
            (6.5, 0.5, 3.5, 0.5),
        ),
        ((4.5, 7), (4.6, 9, 6.8, 10.7)),
    ],
    "S": [
        (
            (6.5, 3.5),
            (6.5, 0.5, 3.5, 0.5),
            (0.5, 0.5, 0.5, 3.2),
            (0.5, 4.9, 3.5, 5.5),
            (6.5, 6.1, 6.5, 7.8),
            (6.5, 10.5, 3.5, 10.5),
            (0.5, 10.5, 0.5, 7.5),
        )
    ],
    "T": [((0, 0.5), (7, 0.5)), ((3.5, 0.5), (3.5, 11))],
    "U": [((0.5, 0), (0.5, 7), (0.5, 10.5, 3.5, 10.5), (6.5, 10.5, 6.5, 7), (6.5, 0))],
    "V": [((0.5, 0), (0.6, 4, 3.5, 10.5), (6.4, 4, 6.5, 0))],
    "W": [((0.5, 0), (0.5, 10.5), (3.5, 4.5), (6.5, 10.5), (6.5, 0))],
    "X": [((0.5, 0), (6.5, 11)), ((6.5, 0), (0.5, 11))],
    "Z": [((0, 0.5), (6.5, 0.5), (0.5, 10.5), (7, 10.5))],
    "b": [
        (
            (1.5, 1),
            (1.5, 10.5),
            (4, 10.5),
            (6.5, 10.5, 6.5, 7.5),
            (6.5, 4.5, 4, 4.5),
            (1.5, 4.5),
        )
    ],
    "c": [
        (
            (6.5, 5),
            (6, 3.5, 4, 3.5),
            (1.5, 3.5, 1.5, 7),
            (1.5, 10.5, 4, 10.5),
            (6, 10.5, 6.5, 9),
        )
    ],
    "d": [
        (
            (6.5, 1),
            (6.5, 10.5),
            (4, 10.5),
            (1.5, 10.5, 1.5, 7.5),
            (1.5, 4.5, 4, 4.5),
            (6.5, 4.5),
        )
    ],
    "f": [((5, 1.5), (3.5, 1.5, 3.5, 3), (3.5, 11)), ((1, 4.5), (6, 4.5))],
    "g": [
        ((6.2, 3), (6.2, 8.35), (6.2, 10.5, 3.8, 10.5), (2.3, 10.5, 1.3, 9.5)),
        (
            (6.2, 5.75),
            (6.2, 3.5, 3.8, 3.5),
            (1.4, 3.5, 1.4, 5.75),
            (1.4, 8, 3.8, 8),
            (6.2, 8, 6.2, 5.75),
        ),
    ],
    "j": [
        ((5.5, 2), (5.5, 3)),
        ((5.5, 4), (5.5, 8.5), (5.5, 10.5, 3.5, 10.5), (1.5, 10.5, 1.5, 8)),
    ],
    "m": [
        ((0.5, 3), (0.5, 11)),
        ((0.5, 5.5), (1.4, 3.5, 2.4, 3.5), (3.5, 3.5, 3.5, 5.5), (3.5, 11)),
        ((3.5, 5.5), (4.4, 3.5, 5.4, 3.5), (6.5, 3.5, 6.5, 5.5), (6.5, 11)),
    ],
    "p": [
        ((1.5, 3), (1.5, 11)),
        (
            (1.5, 6),
            (1.5, 3.5, 4, 3.5),
            (6.5, 3.5, 6.5, 6),
            (6.5, 8.5, 4, 8.5),
            (1.5, 8.5, 1.5, 6),
        ),
    ],
    "q": [
        ((6.5, 3), (6.5, 11)),
        (
            (1.5, 6),
            (1.5, 3.5, 4, 3.5),
            (6.5, 3.5, 6.5, 6),
            (6.5, 8.5, 4, 8.5),
            (1.5, 8.5, 1.5, 6),
        ),
    ],
    "w": [((0.5, 3), (0.5, 10.5), (3.5, 4.5), (6.5, 10.5), (6.5, 3))],
    "x": [
        ((0.5, 3.3), (3.5, 6.5), (3.5, 7.5), (6.5, 10.7)),
        ((6.5, 3.3), (3.5, 6.5), (3.5, 7.5), (0.5, 10.7)),
    ],
    "z": [((0, 3.5), (6.5, 3.5), (0.5, 10.5), (7, 10.5))],
    "O": [
        (
            (3.5, 0.5),
            (0.5, 0.5, 0.5, 4),
            (0.5, 7),
            (0.5, 10.5, 3.5, 10.5),
            (6.5, 10.5, 6.5, 7),
            (6.5, 4),
            (6.5, 0.5, 3.5, 0.5),
        )
    ],
    "R": [
        (
            (0.5, 11),
            (0.5, 0.5),
            (4.5, 0.5),
            (6.5, 0.5, 6.5, 3),
            (6.5, 5.5, 4.5, 5.5),
            (0.5, 5.5),
        ),
        ((4, 5.5), (6.2, 8.4, 6.5, 11)),
    ],
    "Y": [((0.5, 0), (0.7, 2, 3.5, 5.5), (6.3, 2, 6.5, 0)), ((3.5, 5.5), (3.5, 11))],
    "a": [
        (
            (1.5, 4.9),
            (1.6, 3.5, 3.5, 3.5),
            (5.5, 3.5, 5.5, 5.5),
            (5.5, 9),
            (5.5, 10.5, 7, 10.5),
        ),
        (
            (5.5, 6.5),
            (3.4, 6.5),
            (1.5, 6.5, 1.5, 8.5),
            (1.5, 10.5, 3.4, 10.5),
            (5.5, 10.5, 5.5, 8.5),
        ),
    ],
    "e": [
        (
            (1.5, 6.5),
            (6.5, 6.5),
            (6.5, 3.5, 4, 3.5),
            (1.5, 3.5, 1.5, 6.8),
            (1.5, 10.5, 4, 10.5),
            (6, 10.5, 6.5, 8.5),
        )
    ],
    "h": [((2.5, 1), (2.5, 11)), ((2.5, 5.5), (5, 5.5), (6.5, 5.5, 6.5, 7), (6.5, 11))],
    "i": [((3.5, 2), (3.5, 3)), ((3.5, 4), (3.5, 11))],
    "k": [
        ((2.5, 1), (2.5, 11)),
        ((2.5, 8.5), (6.7, 4.2)),
        ((4.5, 6.5), (6.5, 8, 6.5, 11)),
    ],
    "l": [((3.5, 1), (3.5, 11))],
    "n": [
        ((0.5, 3), (0.5, 11)),
        ((0.5, 6.6), (2, 3.5, 4, 3.5), (5.5, 3.5, 5.5, 5.6), (5.5, 11)),
    ],
    "o": [
        (
            (3.5, 3.5),
            (0.5, 3.5, 0.5, 7),
            (0.5, 10.5, 3.5, 10.5),
            (6.5, 10.5, 6.5, 7),
            (6.5, 3.5, 3.5, 3.5),
        )
    ],
    "r": [((1.5, 3), (1.5, 11)), ((1.5, 7.4), (4.4, 4.5, 5.3, 4.5), (7, 4.5))],
    "s": [
        (
            (6.5, 5.4),
            (6.5, 3.5, 4, 3.5),
            (1.5, 3.5, 1.5, 5.3),
            (1.5, 6.2, 4, 7),
            (6.5, 7.8, 6.5, 8.8),
            (6.5, 10.5, 4, 10.5),
            (1.5, 10.5, 1.5, 8.6),
        )
    ],
    "t": [((3.5, 1), (3.5, 11)), ((1, 4.5), (6, 4.5))],
    "u": [
        ((1.5, 3), (1.5, 8.4), (1.5, 10.5, 4, 10.5), (6.5, 10.5, 6.5, 8.4), (6.5, 3))
    ],
    "v": [((0.5, 3), (0.7, 6, 3.5, 10.5), (6.3, 6, 6.5, 3))],
    "y": [
        ((1.5, 3), (1.5, 5.8), (1.5, 7.5, 3.2, 7.5), (6.5, 7.5)),
        ((6.5, 3), (6.5, 7.5), (6.5, 10.5, 3.6, 10.5), (1, 10.5)),
    ],
}


STROKES.update(LINING)
STROKES.update(dict(variants(STROKES)))


@lru_cache(maxsize=len(STROKES))
def stencil(char):
    width, height = 8, 12
    weight = 1.03
    if char.startswith("compact"):
        width, height = 6, 5
        weight = 0.85
    elif len(char) > 1:
        height = 8
        weight = 1.04 if char[-1].islower() or char[-1] in "/×" else 1.24
    return rasterize(STROKES[char], (width, height), weight)


def rasterize(paths, size, weight):
    """Render native-cell quadratic strokes into a 4× ink mask."""
    scale = 32
    width, height = size
    mask = Image.new("L", (width * scale, height * scale))
    draw = ImageDraw.Draw(mask)
    for path in paths:
        points = [path[0]]
        for command in path[1:]:
            if len(command) == 2:
                points.append(command)
                continue
            x, y = points[-1]
            cx, cy, u, v = command
            for t in np.linspace(0, 1, 25)[1:]:
                a, b, c = (1 - t) ** 2, 2 * (1 - t) * t, t * t
                points.append((a * x + b * cx + c * u, a * y + b * cy + c * v))
        draw.line(
            [(round(x * scale), round(y * scale)) for x, y in points],
            fill=255,
            width=round(scale * weight),
            joint="curve",
        )
    return (
        np.asarray(
            mask.resize((width * 4, height * 4), Image.Resampling.LANCZOS), np.float32
        )
        / 255
    )


@lru_cache(maxsize=len(STROKES))
def silhouette(char):
    """Provide one pixel of dark edging and a lower-right shadow in 4× space."""
    core = Image.fromarray(np.uint8(stencil(char) * 255))
    outline = core.filter(ImageFilter.MaxFilter(3))
    shadow = Image.new("L", core.size)
    offset = 1 if char.startswith("compact") else 2
    shadow.paste(outline, (offset, offset))
    return Image.fromarray(np.maximum(np.asarray(outline), np.asarray(shadow)))


def render(source, char=None):
    """Output RGB only. Enhanced restores coverage and PS1 blending per key."""
    raw = np.asarray(source)
    visible = raw[:, :, 3] != 0
    size = tuple(4 * n for n in source.size)
    if not visible.any():
        return Image.new("RGB", size)
    colors = raw[visible, :3]
    low = colors.min(axis=0).astype(np.float32)
    high = colors.max(axis=0).astype(np.float32)
    if char in STROKES and stencil(char).shape == size[::-1]:
        # Shadowless ASCII and the quantity mark lack an outline ink in their CLUT.
        if char.startswith("ascii") or char == "small×":
            low = np.minimum(low, [28, 26, 34])
        strength = stencil(char)[:, :, None]
        return Image.fromarray((low + (high - low) * strength).round().astype(np.uint8))
    # Interpolate each channel independently to preserve colored and fading CLUTs.
    rgb = np.where(visible[:, :, None], raw[:, :, :3], low).astype(np.uint8)
    sample = np.asarray(
        Image.fromarray(rgb).resize(size, Image.Resampling.BICUBIC), np.float32
    )
    strength = (sample - low) / np.maximum(high - low, 1)
    strength = np.clip((strength - 0.44) * 1.5 + 0.5, 0, 1)
    return Image.fromarray((low + (high - low) * strength).round().astype(np.uint8))


def cells(fonts):
    # The USA font page holds the quantity mark and compact stat strip
    # outside the four named faces.
    with Image.open(fonts / "sheet.png") as sheet:
        yield ("small", "×"), sheet.crop((80, 0, 88, 8)).convert("RGBA")
        yield ("message", "Ƶ"), sheet.crop((136, 84, 144, 96)).convert("RGBA")
        yield ("message", '"'), sheet.crop((24, 108, 32, 120)).convert("RGBA")
        for i, char in enumerate("0123456789?"):
            x = 176 + i * 6
            yield ("compact", char), sheet.crop((x, 216, x + 6, 221)).convert("RGBA")
    for path in sorted(fonts.glob("*.json")):
        face = json.loads(path.read_text())
        with Image.open(path.with_suffix(".png")) as atlas:
            for glyph in face["glyphs"]:
                if "atlas" not in glyph:
                    continue
                x, y = glyph["atlas"]["x"], glyph["atlas"]["y"]
                w, h = glyph["cell"]["width"], glyph["cell"]["height"]
                yield (
                    (face["face"], glyph["char"]),
                    atlas.crop((x, y, x + w, y + h)).convert("RGBA"),
                )


def signature(image):
    return image.size, image.getchannel("A").tobytes()


def matches(atlas, sizes):
    full = defaultdict(list)
    partial = defaultdict(list)
    for key, cell in atlas.items():
        full[signature(cell)].append(key)
        for w, h in sizes:
            if (w, h) == cell.size:
                continue
            for y in range(cell.height - h + 1):
                for x in range(cell.width - w + 1):
                    crop = cell.crop((x, y, x + w, y + h))
                    partial[((w, h), crop.tobytes())].append((*key, x, y))
    return full, partial


def template(face, char):
    if not face or not char:
        return None
    key = char if face == "message" else face + char
    return key if key in STROKES else None


def ink_shape(source):
    raw = np.asarray(source)
    value = raw[:, :, :3].max(axis=2)
    visible = raw[:, :, 3] != 0
    return visible & (value > value[visible].min(initial=255))


def coverage(info):
    if info.get("stencil"):
        return silhouette(info["stencil"])
    if info["kind"] == "crop":
        # Identical flat colors do not guarantee identical silhouettes.
        pieces = []
        for face, char, x, y in info["shape"]:
            glyph = template(face, char)
            if not glyph:
                return None
            pieces.append(
                silhouette(glyph).crop(
                    (4 * x, 4 * y, 4 * x + info["width"], 4 * y + info["height"])
                )
            )
        first = pieces[0]
        if first.getextrema()[1] >= 128 and all(mask == first for mask in pieces[1:]):
            return first
    return None


def draw(source, atlas, full, partial):
    shapes = full.get(signature(source), [])
    exact = [key for key in shapes if atlas[key].tobytes() == source.tobytes()]
    if shapes:
        choices = exact or shapes
        if not exact and len(choices) > 1:
            # Compact 0, 3 and 8 share their complete outer silhouette.
            ink = ink_shape(source)
            ink_matches = [
                k for k in choices if np.array_equal(ink, ink_shape(atlas[k]))
            ]
            choices = ink_matches or choices
        face, char = choices[0] if len(choices) == 1 else (None, None)
        glyph = template(face, char)
        if set(choices) == {("ascii", "0"), ("ascii", "O")}:
            glyph = "ascii0"
        return render(source, glyph), {
            "kind": "exact" if exact else "shade",
            "shape": choices,
            "stencil": glyph,
        }
    fragments = partial.get((source.size, source.tobytes()), [])
    if not fragments:
        return None, {"kind": "unidentified", "shape": []}
    crops = []
    for face, char, x, y in fragments:
        parent = render(atlas[face, char], template(face, char))
        crops.append(
            parent.crop((4 * x, 4 * y, 4 * (x + source.width), 4 * (y + source.height)))
        )
    # Identical strips can belong to distinct glyphs. Do not copy a neighbor's curves.
    agree = all(im.tobytes() == crops[0].tobytes() for im in crops[1:])
    return (crops[0] if agree else render(source)), {
        "kind": "crop" if agree else "shared",
        "width": crops[0].width,
        "height": crops[0].height,
        "shape": fragments,
    }


def build(root, output):
    atlas = dict(cells(root / "work/t2-prepared/ui/fonts"))
    originals = root / "originals"
    rows = json.loads((originals / "textures.json").read_text())
    lettering = [r for r in rows if r["pack"].startswith("faithful-lettering-")]
    if not lettering or not atlas:
        raise ValueError("Missing lettering or font atlas")
    full, partial = matches(atlas, {(r["width"], r["height"]) for r in lettering})
    edits = output / "edits"
    (edits / "coverage").mkdir(parents=True)
    records = []
    for row in lettering:
        key = row["id"]
        with Image.open(originals / row["pack"] / f"{key}.png") as im:
            result, info = draw(im.convert("RGBA"), atlas, full, partial)
        mask = coverage(info)
        if mask is not None:
            mask.save(edits / "coverage" / f"{key}.png")
        if result is not None:
            result.save(edits / f"{key}.png")
        records.append(
            {
                "key": key,
                "pack": row["pack"],
                "clut": row["clut"],
                "edited": result is not None,
                "coverage": mask is not None,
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
    rows = build(args.root, args.output)
    print(sum(r["edited"] for r in rows), "edits from", len(rows), "lettering keys")


if __name__ == "__main__":
    main()
