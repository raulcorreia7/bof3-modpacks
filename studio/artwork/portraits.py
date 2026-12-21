"""Cross-check menu portraits against decoded PS1 uploads and Enhanced captures."""

import argparse
import json
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

from ..sources import load_prepared, load_sources
from .icons import Icon, decode, measured, sheet

# Menu_DrawPortrait uses character IDs. Pajamas Ryu reuses young Ryu's cell.
NAMES = (
    "Ryu (young)",
    "Nina (young)",
    "Garr",
    "Teepo",
    "Rei",
    "Momo",
    "Peco",
    "Ryu (adult)",
    "Nina (adult)",
    "Ryu (pajamas)",
    "Whelp",
    "Rei (bandaged)",
)


def read_portrait(catalog, record, shop=False):
    x, y = record["clut"]
    u, v, w, h = record["rect"]
    index = record["record"]
    if not (
        0 <= index < len(NAMES)
        and x % 16 == 0
        and 0 <= x < 256
        and y in (481, 482)
        and u >= 0
        and v >= 0
        and (w, h) == (40, 48)
    ):
        raise ValueError(f"Invalid atlas record {record['id']}")
    directory = catalog / "texture" / Path(record["source"]).with_suffix("")
    # Each overlay uploads the shared portrait sheet from a different EMI slot.
    views = list(directory.glob(f"*.clut-{x}-{y}.png"))
    if len(views) != 1:
        raise ValueError(f"Ambiguous or missing portrait upload for {record['id']}")
    page = views[0].with_name(views[0].name.split(".")[0] + ".img")
    palette_path = catalog / f"palette/BIN/ETC/FIRST/{y - 480 + 8}.clut"
    palettes = np.fromfile(palette_path, "<u2").reshape(16, 16)
    if palettes[x // 16].tolist() != record["clut_words"]:
        raise ValueError(f"Palette mismatch for {record['id']}")
    icon = Icon(
        "portrait", index, NAMES[index], (u, v, w, h), x // 16, record["source"]
    )
    key, raw, image = decode(icon, {icon.source: sheet(page)}, palettes)
    verify_image(image, Path(record["path"]))
    if shop:
        # Shop_DrawPortraitSprite offsets both UV axes before submitting its sprite.
        crop = icon._replace(rect=(u + 3, v + 5, 36, 40))
        return decode(crop, {icon.source: sheet(page)}, palettes)
    return key, raw, image


def verify_image(expected, path):
    with Image.open(path) as png:
        if (
            png.size != expected.size
            or png.convert("RGBA").tobytes() != expected.tobytes()
        ):
            raise ValueError(f"Portrait mismatch for {path}")


def export(root, output, dumps=(), shop=False):
    catalog = root / "work/t1-extracted/catalog"
    prepared = load_prepared(root / "work/t2-prepared", "textures")
    indexed = load_sources(root / "sources.json")
    owners = {
        r["id"]: r["pack"]
        for r in json.loads((root / "originals/textures.json").read_text())
    }
    captures = output / "candidates"
    captures.mkdir(parents=True)
    rows = {}
    contact = Image.new("RGB", (4 * 160, 3 * 190), "#202830")
    draw = ImageDraw.Draw(contact)
    for record in prepared["textures"]:
        if record["kind"] != "portrait":
            continue
        if shop and record["source"] != "BIN/ETC/SHOP.EMI":
            continue
        key, raw, image = read_portrait(catalog, record, shop)
        u, v, _, _ = record["rect"]
        if shop:
            u += 3
            v += 5
        index = record["record"]
        if key not in rows:
            x, y = record["clut"]
            clut = 64 * y + x // 16
            pack = owners.get(key)
            observed = measured(key, raw, dumps, indexed)
            if pack:
                verify_image(image, root / "originals" / pack / f"{key}.png")
            else:
                meta = {
                    "id": key,
                    "width": image.width,
                    "height": image.height,
                    "page_x": 896,
                    "page_y": 256,
                    "bpp": 0,
                    "clut": clut,
                    "observed": observed,
                }
                (captures / f"{key}.bin").write_bytes(raw)
                (captures / f"{key}.json").write_text(json.dumps(meta))
            rows[key] = {
                "key": key,
                "pack": pack,
                "observed": observed,
                "clut": hex(clut),
                "rect": [u, v, *image.size],
                "records": [],
                "sources": [],
            }
        row = rows[key]
        row["sources"].append(record["id"])
        if index not in row["records"]:
            row["records"].append(index)
            x, y = 160 * (index % 4), 190 * (index // 4)
            contact.paste(
                image.resize(
                    (image.width * 3, image.height * 3), Image.Resampling.NEAREST
                ),
                (x + 18, y + 4),
            )
            draw.text((x + 8, y + 150), f"{index:02} · {NAMES[index]}", fill="#ffe4a8")
            draw.text(
                (x + 8, y + 165), key, fill="#9aebcf" if row["observed"] else "#efaa91"
            )
    if not rows:
        raise ValueError("No prepared portrait records")
    complete = sorted(rows.values(), key=lambda row: min(row["records"]))
    installed = [row for row in complete if row["pack"]]
    for name, data in (("index", installed), ("complete", complete)):
        (output / f"{name}.json").write_text(json.dumps(data, indent=2) + "\n")
    contact.save(output / "contact.png")
    return complete


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--dump", type=Path, action="append", default=[])
    parser.add_argument(
        "--shop",
        action="store_true",
        help="Index the smaller shop comparison portraits",
    )
    args = parser.parse_args()
    rows = export(args.root, args.output, args.dump, args.shop)
    print(
        len(rows),
        "unique keys,",
        sum(r["observed"] for r in rows),
        "observed,",
        sum(not r["pack"] for r in rows),
        "missing",
    )


if __name__ == "__main__":
    main()
