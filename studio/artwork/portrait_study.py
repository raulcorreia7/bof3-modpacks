"""Rebuild private portrait edits and review sheets from existing Enhanced editions."""

import argparse
import json
from pathlib import Path
from zipfile import ZipFile

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

from ..paths import studio_root
from ..processing.reconstruct import edge_colors
from ..styles import pack_path
from ..textures import cook
from .details import ART, raster, tile
from .portraits import NAMES

# Character IDs fix the registration of hand-edited strokes to each specific draw.
# ID 9 uses the same upload as ID 0.
PORTRAITS = {
    0: "40x48-380bcfc82c331af8",
    1: "40x48-3da434cd31f25453",
    2: "40x48-d43f3e92605ad82a",
    3: "40x48-2b7bfe209454b7d4",
    4: "40x48-570d1eb6246e8e6c",
    5: "40x48-daf447917ee299f2",
    6: "40x48-d44e342e68dbf3fc",
    7: "40x48-6bf1070d7d54028a",
    8: "40x48-a37977bda2c7ac4e",
    10: "40x48-6fc8764e0b479623",
    11: "40x48-8a79c67a4ed33e51",
}
SIZE = (160, 192)
SOURCE = ("revamp", "rework", "ultralite", "anime")
VIEWS = ("original", *SOURCE, "soft", "clean", "finished")


def shop_crop(image, scale=1):
    return image.crop(tuple(n * scale for n in (3, 5, 39, 45)))


def shop_key(native, variants):
    crop = shop_crop(native).tobytes()
    matches = [key for key, image in variants.items() if image.tobytes() == crop]
    if len(matches) != 1:
        raise ValueError(f"Expected one matching shop crop, got {matches}")
    return matches[0]


def read_pack(root, edition):
    path = pack_path(root, edition, "portraits")
    if edition != "rework" and not path.exists():
        from ..processing.treatment import Treatment
        from ..revamp import load_originals

        # A partial library needs only this sheet's input to run the same model.
        base = pack_path(root, "faithful", "portraits")
        with ZipFile(base) as archive:
            native = load_originals(archive, root / "originals" / base.stem)
        rendered = Treatment(edition).render(native, "portraits")
        return {Path(name).stem: image for name, image in rendered.items()}
    images = {}
    with ZipFile(path) as archive:
        for name in archive.namelist():
            if name.startswith("media/render/"):
                with archive.open(name) as file, Image.open(file) as image:
                    images[Path(name).stem] = image.convert("RGB")
    return images


def anchor(lines, original):
    """Correct low-frequency model color drift without tracing source pixel edges."""
    smoothing = ImageFilter.GaussianBlur(3.2)
    target = np.asarray(original.filter(smoothing), dtype=np.float32)
    estimate = np.asarray(lines.filter(smoothing), dtype=np.float32)
    offset = np.clip(target - estimate, -28, 28)
    return Image.fromarray(
        np.clip(np.asarray(lines) + offset * 0.96, 0, 255).round().astype(np.uint8)
    )


def finish(native, sources, ink):
    if native.size != (40, 48) or ink.size != SIZE or not ink.getbbox():
        raise ValueError("Invalid native portrait or missing detail layer")
    if any(image.size != SIZE for image in sources.values()):
        raise ValueError("Expected 4× portrait sources")
    original = edge_colors(native).resize(SIZE, Image.Resampling.NEAREST)
    soft = Image.blend(sources["rework"], sources["anime"], 0.46)
    # Model proportions stay fixed for reproducible edits after a Rework recook.
    clean = anchor(Image.blend(sources["anime"], sources["ultralite"], 0.24), original)
    finished = Image.composite(ink.convert("RGB"), clean, ink.getchannel("A"))
    return {
        "original": original,
        **sources,
        "soft": soft,
        "clean": clean,
        "finished": finished,
    }


def palette_error(images):
    """Mean absolute RGB drift after blurring 1.5 native pixels to ignore edge phase."""
    blur = ImageFilter.GaussianBlur(6)
    target = np.asarray(images["original"].filter(blur), dtype=np.float32)
    return {
        name: round(float(np.abs(np.asarray(image.filter(blur)) - target).mean()), 4)
        for name, image in images.items()
    }


def contact(rows, views, path, scale=1):
    example = next(iter(rows.values()))[views[0]]
    w, h = (round(n * scale) for n in example.size)
    sheet = Image.new("RGB", (len(views) * w + 90, len(rows) * (h + 3) + 25), "#192537")
    draw = ImageDraw.Draw(sheet)
    for i, view in enumerate(views):
        label = "New" if w <= 40 and view == "finished" else view.title()
        draw.text((90 + w * i, 5), label, fill="#91ebcc")
    for j, (index, images) in enumerate(rows.items()):
        y = 25 + j * (h + 3)
        draw.text((4, y + h // 2 - 7), NAMES[index])
        for i, view in enumerate(views):
            image = images[view]
            if image.size != (w, h):
                image = image.resize((w, h), Image.Resampling.LANCZOS)
            sheet.paste(image, (90 + w * i, y), image.getchannel("A"))
    sheet.save(path)


def preview(image, original):
    rgba = image.copy()
    rgba.putalpha(original.getchannel("A").resize(image.size, Image.Resampling.NEAREST))
    return rgba


def build(root, output, art=ART / "portrait-ink.svg"):
    native_dir = root / "originals/faithful-portraits-01"
    variants = {}
    for path in native_dir.glob("36x40-*.png"):
        with Image.open(path) as image:
            variants[path.stem] = image.convert("RGBA")
    packs = {name: read_pack(root, name) for name in SOURCE}
    master = raster(art)
    edits = output / "edits"
    edits.mkdir(parents=True)
    records = []
    rows = {}
    shops = {}
    for i, key in PORTRAITS.items():
        with Image.open(native_dir / f"{key}.png") as original:
            native = original.convert("RGBA")
        shop = shop_key(native, variants)
        sources = {name: images[key] for name, images in packs.items()}
        layer = tile(master, i % 4 * 160, i // 4 * 192, *SIZE)
        images = finish(native, sources, layer)
        images["finished"].save(edits / f"{key}.png")
        crop = shop_crop(images["finished"], 4)
        crop.save(edits / f"{shop}.png")
        rows[i] = {view: preview(image, native) for view, image in images.items()}
        shops[i] = {
            "original": preview(shop_crop(images["original"], 4), variants[shop]),
            "rework": preview(packs["rework"][shop], variants[shop]),
            "finished": preview(crop, variants[shop]),
        }
        records.append(
            {
                "id": i,
                "name": NAMES[i],
                "menu": key,
                "shop": shop,
                "blurred_rgb_mae": palette_error(images),
            }
        )
    if {p.stem for p in edits.glob("*.png")} != packs["rework"].keys():
        raise ValueError("Unaccounted portrait pack entries")
    (output / "index.json").write_text(json.dumps(records, indent=2) + "\n")
    contact(rows, VIEWS, output / "compare.png")
    contact(shops, ("original", "rework", "finished"), output / "shops.png")
    contact(rows, ("original", "rework", "finished"), output / "compact.png", 0.5)
    contact(rows, ("rework", "finished"), output / "native.png", 0.25)
    cook(
        root / "editions/rework/packs",
        edits,
        output / "packs",
        optimize=True,
        changed_only=True,
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="Fresh private output folder")
    parser.add_argument("--root", type=Path, default=studio_root())
    parser.add_argument("--art", type=Path, default=ART / "portrait-ink.svg")
    args = parser.parse_args()
    build(args.root, args.output, args.art)


if __name__ == "__main__":
    main()
