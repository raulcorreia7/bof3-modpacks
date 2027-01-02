"""Reconstruct UI and inventory from the USA game's palette samples and optional traced SVGs."""

import argparse
import json
import subprocess
import xml.etree.ElementTree as ET
from collections import defaultdict
from hashlib import sha256
from io import BytesIO
from pathlib import Path
from zipfile import ZipFile

import numpy as np
from PIL import Image, ImageDraw

from pack_writer import write_pack

from ..paths import STUDIO_DIR
from ..processing.reconstruct import edge_colors
from ..textures import index_packs
from . import icons, item_originals, panels
from .items import cutout


def distance(a, b):
    return np.max(np.abs(a - b), axis=-1)


def average(values):
    window = np.lib.stride_tricks.sliding_window_view(
        np.pad(values, 1, mode="edge"), (3, 3)
    )
    return window.mean(axis=(-1, -2))


def diagonal(a, b, c, d):
    """Choose the continuous diagonal in each 2×2 source cell (A B / C D)."""
    ad, bc = distance(a, d), distance(b, c)
    direction = (bc - ad) * 1.5 / (bc + ad + 10)
    # A thin diagonal blade or letter stroke can alternate with shaded
    # outline pixels. Resolve these ties using the surrounding edge direction.
    cross = np.minimum.reduce(
        [distance(a, b), distance(c, d), distance(a, c), distance(b, d)]
    )
    checker = (cross >= 40) & (ad <= cross) & (bc <= cross)
    if checker.any():
        along, across = average(ad), average(bc)
        direction[checker] = (3 * (across - along) / (across + along + 10))[checker]
    return np.clip(direction, -1, 1)


def weights(direction, power=2.15):
    # Nine samples per output pixel. Transfer bilinear weight to the
    # continuous diagonal without introducing any new color endpoints.
    y, x = (np.mgrid[:12, :12].astype(np.float32) + 0.5) / 12
    base = np.stack(((1 - x) * (1 - y), x * (1 - y), (1 - x) * y, x * y))
    bias = direction[:, :, None, None]
    transfer = bias * np.where(
        bias > 0, np.minimum(base[1], base[2]), np.minimum(base[0], base[3])
    )
    sign = np.array([1, -1, -1, 1], np.float32)
    result = base[:, None, None] + sign[:, None, None, None, None] * transfer
    # Narrow the transition across the edge. Convex interpolation can't ring.
    result = np.maximum(0, result) ** power
    return result / result.sum(axis=0)


def trace(image):
    """Return a straight RGBA 4× asset with its original pixel centers locked."""
    pixels = np.array(image.convert("RGBA"), dtype=np.float32)
    h, w = pixels.shape[:2]
    pixels[pixels[:, :, 3] == 0] = 0
    border = np.pad(pixels, ((1, 1), (1, 1), (0, 0)), mode="edge")
    cell = np.stack(
        (border[:-1, :-1], border[:-1, 1:], border[1:, :-1], border[1:, 1:])
    )
    blend = weights(diagonal(*cell))
    # Filter premultiplied samples so empty texels cannot darken outlines.
    cell[:, :, :, :3] *= cell[:, :, :, 3:] / 255
    samples = np.einsum("kabxy,kabc->axbyc", blend, cell)
    interior = samples.reshape((h + 1) * 12, (w + 1) * 12, 4)[6:-6, 6:-6]
    return _resolve(interior.reshape(4 * h, 3, 4 * w, 3, 4), pixels)


def _resolve(samples, pixels):
    """Average subpixels in premultiplied space and preserve every 2×2 anchor."""
    h, w = pixels.shape[:2]
    result = samples.mean(axis=(1, 3))
    result[:, :, :3] *= 255 / np.maximum(result[:, :, 3:], 0.0001)
    blocks = np.clip(np.rint(result), 0, 255).astype(np.uint8).reshape(h, 4, w, 4, 4)
    blocks[:, 1:3, :, 1:3] = pixels[:, None, :, None]
    return Image.fromarray(blocks.reshape(4 * h, 4 * w, 4))


def _smooth(values, sigma):
    """Separable Gaussian over the two spatial axes, extending the end pixels."""
    radius = int(np.ceil(3 * sigma))
    kernel = np.exp(
        -0.5 * (np.arange(-radius, radius + 1, dtype=np.float32) / sigma) ** 2
    )
    kernel /= kernel.sum()
    for axis in (0, 1):
        padding = [(0, 0)] * values.ndim
        padding[axis] = (radius, radius)
        padded = np.pad(values, padding, mode="edge")
        windows = np.lib.stride_tricks.sliding_window_view(
            padded, len(kernel), axis=axis
        )
        values = np.einsum("...i,i->...", windows, kernel)
    return values


def _stroke_direction(a, b, c, d):
    """Positive for a continuous TL–BR stroke, negative for TR–BL."""
    ad, bc = distance(a, d), distance(b, c)
    p, q = ad + _smooth(ad, 0.58), bc + _smooth(bc, 0.58)
    local = (q - p) / (p + q + 28)
    # A thin diagonal highlight can look like a checkerboard. Prefer the
    # orientation of its surrounding stroke when opposing edges both contrast.
    neighbors = np.minimum.reduce(
        [distance(a, b), distance(c, d), distance(a, c), distance(b, d)]
    )
    crossing = np.clip((neighbors - 0.5 * np.minimum(ad, bc)) / 75, 0, 0.94)
    x, y = average(ad), average(bc)
    support = (y - x) / (x + y + 18)
    return np.clip(4 * (local + crossing * (support - local)), -1, 1)


def _palette_field(indices, palette):
    """Project palette membership into the spaces between samples at 12×."""
    h, w = indices.shape
    grid = np.pad(indices, 1, mode="edge")
    corners = np.stack((grid[:-1, :-1], grid[:-1, 1:], grid[1:, :-1], grid[1:, 1:]))
    adjusted = weights(_stroke_direction(*palette[corners]), power=1.15)
    colors = np.eye(len(palette), dtype=np.float32)[corners]
    field = np.einsum("kabxy,kabc->axbyc", adjusted, colors)
    return field.reshape((h + 1) * 12, (w + 1) * 12, -1)[6:-6, 6:-6]


def _palette_vote(field, palette, affinity, sigma, shared, margin):
    votes = _smooth(field, sigma * 12)
    votes += shared * (votes @ affinity - votes)
    winners = np.maximum(votes - votes.max(axis=-1, keepdims=True) + margin, 0) ** 2
    winners /= winners.sum(axis=-1, keepdims=True)
    return winners @ palette


def repaint(image, *, fine=False, refine=False):
    """Return straight RGBA at 4×. Intended for binary, ≤16-color PS1 icon sprites."""
    rgba = np.array(image.convert("RGBA"))
    rgba[rgba[:, :, 3] == 0] = 0
    h, w = rgba.shape[:2]
    palette, ids = np.unique(rgba.reshape(-1, 4), axis=0, return_inverse=True)
    if max(h, w) > 24 or len(palette) > 16 or np.any(palette[:, 3] % 255):
        raise ValueError("Expected a small binary-alpha 4-bit icon")
    palette = palette.astype(np.float32)
    field = _palette_field(ids.reshape(h, w), palette)
    # Curve boundaries before quantizing. Adjacent shades may vote together,
    # but a dark stroke must not disappear into two bright neighboring colors.
    sigma, shared, margin = (0.19, 0.42, 0.19) if fine or w <= 8 else (0.24, 0.53, 0.21)
    affinity = np.exp(-(distance(palette[:, None], palette[None]) ** 2) / 9800)
    samples = _palette_vote(field, palette, affinity, sigma, shared, margin)
    # Let subtle shading vary continuously. Distant colors stay separated.
    delta = (field @ palette) - samples
    samples += (
        0.18 * np.exp(-((np.abs(delta).max(axis=-1, keepdims=True) / 65) ** 2)) * delta
    )
    # Transparent palette entries are zero, so these samples are premultiplied.
    base = _resolve(samples.reshape(h * 4, 3, w * 4, 3, 4), rgba)
    if not refine:
        return base

    # Narrow the vote at contrasting edges. Keep the underlying Repaint
    # coverage and antialiased fringe, including subpixel glints at the rim.
    colors = _palette_vote(field, palette, affinity, 0.20, 0.28, 0.13)
    finish = _resolve(colors.reshape(h * 4, 3, w * 4, 3, 4), rgba)
    result = np.array(base)
    ink = np.asarray(finish)
    solid = (ink[:, :, 3] >= 128) & (result[:, :, 3] >= 128)
    result[solid, :3] = ink[solid, :3]
    return Image.fromarray(result)


# Horizontal rules in disc coordinates. Each row describes the boundaries
# between bands, the left edge, and the exclusive right edge. Restrict the
# hand finish to these specific masters, away from their curved outlines.
_RULES = {
    "24x24-90efc40facf9e43a": [((4, 5), 8, 15), ((14, 15), 6, 17)],  # Flask
    "24x24-6fc08df279b206b6": [((4, 5, 7, 8, 9, 10), 6, 17)],  # Shield
}


def refine_symbol(source, key):
    """Tighten palette edges and straighten the wheel's small metal details."""
    image = repaint(source, refine=True)
    if key not in _RULES:
        return image
    pixels = np.array(image)
    for boundaries, left, right in _RULES[key]:
        bands = pixels[:, 4 * left : 4 * right, :3]
        for y in boundaries:
            # Adjust only the outer subpixels. Keep both central samples
            # fixed, and leave enough blending to soften the bevel.
            for edge, center in ((4 * y - 1, 4 * y - 2), (4 * y, 4 * y + 1)):
                bands[edge] = np.rint(0.45 * bands[edge] + 0.55 * bands[center])
    return Image.fromarray(pixels)


def sources(root):
    catalog = root / "work/t1-extracted/catalog"
    pages = {
        key: icons.sheet(catalog / f"texture/BIN/ETC/{key}.img") for key in icons.PAGES
    }
    palettes = np.fromfile(catalog / "palette/BIN/ETC/FIRST/8.clut", "<u2").reshape(
        16, 16
    )
    owners = {
        r["id"]: r["pack"]
        for r in json.loads((root / "originals/textures.json").read_text())
    }
    for spec in (*icons.icons(), *icons.EXTRAS):
        key, _, image = icons.decode(spec, pages, palettes)
        if not image.getbbox():
            continue
        if key in owners:
            with Image.open(
                root / "originals" / owners[key] / f"{key}.png"
            ) as original:
                if image.tobytes() != original.convert("RGBA").tobytes():
                    raise ValueError(f"Original disagrees with disc for {key}")
        yield key, spec.kind, spec.icon, spec.name, image
    for i, (key, layers) in enumerate(panels.PANELS.items()):
        with Image.open(root / "originals" / owners[key] / f"{key}.png") as original:
            yield (
                key,
                "panel",
                i,
                " ".join(r[0] for r in layers),
                original.convert("RGBA"),
            )


# Rectangles are native UVs. Enlarged commands overlap adjacent art on the page.
_COMMAND_CROPS = {"atlas": (40, 16, 56, 32), "expanded": (0, 0, 16, 16)}


def reconstruct(source, kind):
    # Render the panels in place. Do not mix the neighboring command's
    # partial columns into the primary button when the draw overruns its UV.
    image = trace(source)
    if crop := _COMMAND_CROPS.get(kind):
        image.paste(trace(source.crop(crop)), (4 * crop[0], 4 * crop[1]))
    return image


def _regions(source, key, kind):
    if kind == "panel":
        for label, x, y in panels.PANELS[key]:
            left, top, right, bottom = panels.REGIONS[label]
            yield (x, y, x + (right - left) // 4, y + (bottom - top) // 4)
    else:
        yield _COMMAND_CROPS.get(kind, (0, 0, *source.size))


def repaint_details(source, key, kind, traced):
    """Refine the color of small isolated symbols while preserving the trace mask."""
    image = traced.copy()
    for box in _regions(source, key, kind):
        detail = repaint(source.crop(box), fine=True)
        # Keep the original trace color wherever a narrowed stroke would leave a hole.
        visible = cutout(detail).getchannel("A")
        image.paste(detail, (box[0] * 4, box[1] * 4), visible)
    image.putalpha(traced.getchannel("A"))
    return image


def installed(path, key, source):
    with ZipFile(path) as pack:
        with Image.open(BytesIO(pack.read(f"media/render/{key}.png"))) as png:
            image = png.convert("RGBA")
        mask = f"media/coverage/{key}.png"
        if mask in pack.namelist():
            with Image.open(BytesIO(pack.read(mask))) as png:
                coverage = png.convert("L")
        else:
            coverage = source.getchannel("A").resize(
                image.size, Image.Resampling.NEAREST
            )
    image.putalpha(coverage)
    return image


def measurements(source, image):
    # Test the binary silhouette that Enhanced actually uses. Center error
    # tracks reversibility; area error measures filtering beyond the anchors.
    rendered = cutout(image)
    native = np.asarray(source).astype(np.int16)
    pix = np.asarray(rendered).astype(np.int16)
    pix[pix[:, :, 3] == 0] = 0
    h, w = native.shape[:2]
    reference = native[:, :, 3] > 0
    expected = reference.repeat(4, 0).repeat(4, 1)
    visible = pix[:, :, 3] > 0
    center = pix.reshape(h, 4, w, 4, 4)[:, 1:3, :, 1:3]
    target = native[:, None, :, None, :]
    down = np.asarray(
        rendered.resize(source.size, Image.Resampling.BOX), dtype=np.int16
    )
    return {
        "expected_pixels": int(expected.sum()),
        "visible_pixels": int(visible.sum()),
        "silhouette_iou": float(
            (expected & visible).sum() / (expected | visible).sum()
        ),
        "native_coverage_errors": int(((down[:, :, 3] >= 128) != reference).sum()),
        "anchor_errors": int(np.any(center != target, axis=-1).sum()),
        "native_rgb_mae": float(
            np.abs(down[:, :, :3] - native[:, :, :3])[reference].mean()
        ),
    }


def contact(path, samples, labels):
    width = max(125, max(r[1].width for r in samples) * 4 + 12)
    heights = [max(98, r[1].height * 4 + 10) for r in samples]
    sheet = Image.new("RGB", (152 + width * len(labels), 40 + sum(heights)), "#171917")
    draw = ImageDraw.Draw(sheet)
    for i, label in enumerate(labels):
        draw.text(
            (152 + width * i + width // 2, 20),
            label,
            anchor="mm",
            fill="#b5ecbc",
            font_size=15,
        )
    y = 40
    for number, ((name, *images), height) in enumerate(
        zip(samples, heights, strict=True)
    ):
        if not number % 2:
            draw.rectangle((0, y, sheet.width, y + height - 1), fill="#2a2a27")
        draw.text(
            (12, y + height // 2), name, anchor="lm", fill="#e8e2d5", font_size=14
        )
        for i, image in enumerate(images):
            scale = min((width - 8) // image.width, (height - 8) // image.height)
            # Same integer magnification in each column, including native.
            if i == 0:
                scale = 4 * (scale // 4)
            tile = image.resize(
                (image.width * scale, image.height * scale), Image.Resampling.NEAREST
            )
            sheet.paste(
                tile,
                (
                    152 + i * width + (width - tile.width) // 2,
                    y + (height - tile.height) // 2,
                ),
                tile,
            )
        y += height
    sheet.save(path)


ART = STUDIO_DIR / "art"
SHEETS = {
    "wheel-fidelity.svg": ("wheel", 24, range(7)),
    "items-fidelity.svg": ("row", 8, (6, 8, 9, 10, 11, 12, 20, 21)),
}


def contour_art():
    """Rasterize each hand trace with its matching original render key."""
    tiles = {}
    for filename, (kind, size, ids) in SHEETS.items():
        path = ART / filename
        source = path.read_bytes()
        keys = [
            g.attrib["data-key"]
            for g in ET.fromstring(source)
            if "data-key" in g.attrib
        ]
        raw = subprocess.check_output(["rsvg-convert", "--zoom", "16", path])
        sheet = Image.open(BytesIO(raw), formats=("PNG",)).convert("RGBA")
        side = 16 * size
        if sheet.size != (side * len(ids), side) or len(set(keys)) != len(ids):
            raise ValueError(f"Unexpected contour layout in {filename}")
        for i, (index, key) in enumerate(zip(ids, keys, strict=True)):
            tile = sheet.crop((side * i, 0, side * (i + 1), side))
            tiles[(kind, index)] = (
                key,
                tile.resize((4 * size, 4 * size), Image.Resampling.BOX),
                {"file": filename, "sha256": sha256(source).hexdigest(), "column": i},
            )
    return tiles


def _export_png(output, folder, key, image):
    path = output / folder / f"{key}.png"
    path.parent.mkdir(parents=True, exist_ok=True)
    image.save(path)
    return {
        "file": path.relative_to(output).as_posix(),
        "sha256": sha256(path.read_bytes()).hexdigest(),
    }


def build(
    root,
    output,
    editions=("revamp", "rework"),
    *,
    contours=None,
    extended=None,
    refine=False,
):
    """Repaint all symbols by default. Explicit contour choices retain their original scope."""
    if extended is None:
        extended = contours is None
    if extended and contours is not None:
        raise ValueError("Extended Repaint requires the source-pixel method")
    if refine and not extended:
        raise ValueError("Refinement requires the extended source-pixel method")
    selected = {(kind, index) for kind, _, ids in SHEETS.values() for index in ids}
    treatment = "repaint" if contours is None else "contours" if contours else "trace"
    if refine:
        treatment = "refine"
    masters = contour_art() if contours else {}
    edits = output / "edits"
    (edits / "coverage").mkdir(parents=True, exist_ok=True)
    packs = {
        edition: index_packs(root / "editions" / edition / "packs")
        for edition in editions
    }
    reports = []
    samples = defaultdict(list)
    row_art = {}
    for key, kind, index, name, source in sources(root):
        image = reconstruct(source, kind)
        variants = {
            label: installed(pack[key], key, source) for label, pack in packs.items()
        }
        master = masters.pop((kind, index), None)
        if extended or (contours is not False and kind in ("wheel", "row")):
            variants["trace"] = image
        method = treatment if (kind, index) in selected else "trace"
        if method == "refine":
            image = refine_symbol(source, key)
        elif method == "repaint":
            image = repaint(source)
        elif extended:
            method = "crisp"
            image = repaint_details(source, key, kind, image)
        elif master:
            expected, image, provenance = master
            if key != expected:
                raise ValueError(f"Contour requires {expected}, disc yielded {key}")
        variants["fidelity"] = image
        metrics = {label: measurements(source, pic) for label, pic in variants.items()}
        if metrics["fidelity"]["native_coverage_errors"] or (
            not master and metrics["fidelity"]["anchor_errors"]
        ):
            raise ValueError(f"Native samples changed in {key}")
        rgb = edge_colors(cutout(image))
        # Enhanced restores its blend bit independently from this mask.
        rgb.save(edits / f"{key}.png")
        coverage = image.getchannel("A")
        if coverage.getextrema()[0] < 255:
            coverage.save(edits / "coverage" / f"{key}.png")
        if kind == "row":
            row_art[index] = (key, source, image)
        reports.append(
            {
                "key": key,
                "kind": kind,
                "icon": index,
                "name": name,
                "method": method,
                "source_png": _export_png(output, "source", key, source),
                "master_png": _export_png(output, "masters", key, image),
                "metrics": metrics,
            }
        )
        if master:
            reports[-1]["master"] = provenance
        if extended or kind != "atlas":
            label = kind.title() + " " + (name or str(index))
            samples[kind].append(
                (label, source, *(cutout(pic) for pic in variants.values()))
            )
    if masters:
        raise ValueError(f"Missing sources for {list(masters)}")
    slots = item_originals.sprite_ids(
        (root / "work/t1-extracted/catalog/code/BIN/ETC/GAME/0.emi0").read_bytes()
    )
    grouped = defaultdict(list)
    items = []
    manifest = ART / "faithful-items.toml"
    entries = {"mod.toml": manifest.read_bytes()}
    compare_items = (root / "items/media/items").is_dir()
    for slot, sprite in slots.items():
        key, source, image = row_art[sprite]
        path = output / "items" / f"{slot}.png"
        path.parent.mkdir(parents=True, exist_ok=True)
        image.save(path)
        entries[f"media/items/{slot}.png"] = path.read_bytes()
        row = {
            "slot": slot,
            "sprite": sprite,
            "key": key,
            "fidelity": measurements(source, image),
        }
        illustrated = root / "items/media/items" / f"{slot}.png"
        old = None
        if illustrated.is_file():
            with Image.open(illustrated) as png:
                old = png.convert("RGBA")
            row["illustrated"] = measurements(source, old)
        if not grouped[sprite]:
            views = [source]
            if compare_items:
                views.append(cutout(old) if old else Image.new("RGBA", image.size))
            if contours is not False:
                views.append(cutout(trace(source)))
            samples["items"].append(
                (f"Slot {slot} · row {sprite}", *views, cutout(image))
            )
        grouped[sprite].append(slot)
        items.append(row)
    write_pack(output / "faithful-items.zip", entries)
    for family, rows in samples.items():
        labels = (
            ["Disc", *(["Illustrated"] if compare_items else []), "Fidelity"]
            if family == "items"
            else ["Disc", *(s.title() for s in editions), "Fidelity"]
        )
        if extended:
            labels[-1:] = [
                "Trace",
                treatment.title() if family in ("wheel", "items", "row") else "Crisp",
            ]
        elif contours is not False and family in ("wheel", "row", "items"):
            labels[-1:] = [
                "Trace",
                "Fidelity" if family == "row" else treatment.title(),
            ]
        contact(output / f"{family}.png", rows, labels)
    report = {"renders": reports, "items": items, "shared": grouped}
    (output / "index.json").write_text(json.dumps(report, indent=2) + "\n")
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("project", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument(
        "--compare",
        nargs="*",
        default=["revamp", "rework"],
        help="Installed editions to measure; specify no names to skip",
    )
    style = parser.add_mutually_exclusive_group()
    style.add_argument(
        "--extended",
        action=argparse.BooleanOptionalAction,
        default=None,
        help="Use Crisp on idle commands, embedded icons and labels (default). Use --no-extended for the earlier wheel and inventory Repaint.",
    )
    style.add_argument(
        "--contours",
        action=argparse.BooleanOptionalAction,
        default=None,
        help="Use hand-traced SVGs with --contours (requires rsvg-convert), or the older diagonal trace with --no-contours. The default repaints from disc pixels.",
    )
    style.add_argument(
        "--refine",
        action="store_true",
        help="Tighten palette boundaries on the wheel and inventory, preserving Repaint coverage and Crisp elsewhere.",
    )
    args = parser.parse_args()
    report = build(
        args.project,
        args.output,
        args.compare,
        contours=args.contours,
        extended=args.extended,
        refine=args.refine,
    )
    print(
        len(report["renders"]),
        "draws,",
        len(report["shared"]),
        "shared sprites,",
        len(report["items"]),
        "items",
    )


if __name__ == "__main__":
    main()
