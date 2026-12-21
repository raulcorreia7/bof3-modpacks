"""Cook editable inventory illustrations into an optional Enhanced texture pack."""

import argparse
import json
import shutil
import xml.etree.ElementTree as ET
from html import escape
from pathlib import Path

from PIL import Image

from pack_writer import write_pack

from .details import ART, SCALE, raster, tile

TABLES = ("items", "weapons", "armor", "accessories", "vital-items")
# Enhanced indexes ItemCategory and the local table ID. Slot zero is always empty.
SHEETS = (
    (0, "supplies", range(1, 25)),
    (0, "treasures", range(25, 56)),
    (0, "fishing", range(56, 92)),
    (1, "blades", range(1, 41)),
    (1, "weapons", range(41, 83)),
    (2, "armor", (*range(1, 33), 67)),
    (2, "guards", range(33, 67)),
    (3, "accessories", range(1, 52)),
    (4, "key-items", range(1, 16)),
)


def overrides(edits):
    if edits is None:
        return {}
    if not edits.is_dir():
        raise ValueError(f"Missing edits folder {edits}")
    allowed = {f"{cat}/{i}.png" for cat, _, ids in SHEETS for i in ids}
    paths = {
        p.relative_to(edits).as_posix(): p
        for p in edits.rglob("*")
        if p.is_file() and p.suffix.lower() == ".png"
    }
    unknown = paths.keys() - allowed
    if unknown:
        raise ValueError(f"Unknown category or item ID in {sorted(unknown)}")
    if not paths:
        raise ValueError(f"No PNG edits in {edits}")
    return paths


def override_image(path):
    with Image.open(path, formats=("PNG",)) as image:
        if image.size != (32, 32) or image.mode != "RGBA" or image.is_animated:
            raise ValueError(f"Expected a single 32×32 RGBA PNG at {path}")
        return image.copy()


def cutout(image):
    """Match the renderer's alpha test while leaving the editable PNG antialiased."""
    result = image.copy()
    result.putalpha(image.getchannel("A").point(lambda x: 255 if x >= 128 else 0))
    return result


def sheet_cells(path, ids):
    tree = ET.parse(path)
    groups = [g for g in tree.iter() if g.get("id", "").startswith("item-")]
    if [g.get("id") for g in groups] != [f"item-{i}" for i in ids]:
        raise ValueError(f"Unexpected item order in {path}")
    image = raster(path)
    if image.size != (256 * SCALE, ((len(ids) + 7) // 8) * 32 * SCALE):
        raise ValueError(f"Expected 8 columns of 32-unit cells in {path}")
    for cell, group in enumerate(groups):
        label = group.findtext("{*}title") or group.get("id")
        yield cell, label, tile(image, cell % 8 * 32, cell // 8 * 32, 32, 32)


def write_gallery(output, rows):
    """Render cutouts for Studio or a self-contained standalone illustration catalog."""
    sheet = Image.new("RGBA", (17 * 40, 18 * 40))
    for pos, row in enumerate(rows):
        with Image.open(output / row["path"]) as source:
            preview = cutout(source)
        sheet.paste(preview, (pos % 17 * 40 + 4, pos // 17 * 40 + 4))
        thumb = output / "preview" / str(row["category"]) / f"{row['id']}.png"
        thumb.parent.mkdir(parents=True, exist_ok=True)
        preview.save(thumb)
    sheet.save(output / "contact.png")

    # Studio owns index.html and consumes the complete index from effects.publish.
    # A standalone pack includes a self-contained contact sheet.
    if all(
        (output / name).is_file() for name in ("items.js", "items.css", "index.html")
    ):
        return
    cards = []
    for row in rows:
        category = row["category"]
        key = f"{category}/{row['id']}"
        name = escape(row["name"])
        path = escape(row["path"])
        svg = escape(row["source"])
        note = " · PNG override" if row["edited"] else ""
        sizes = "".join(
            f'<img loading="lazy" src="preview/{key}.png" width="{n}" height="{n}" alt="">'
            for n in (64, 32, 16, 8)
        )
        cards.append(f"""<article data-category="{category}">
<a class="preview" href="{path}" title="Open RGBA PNG">{sizes}</a>
<strong>{name}</strong><small>{TABLES[category]} · {key}{note}</small>
<a href="{svg}">{Path(svg).name} · cell {row["cell"] + 1}</a>
</article>""")
    options = "".join(
        f'<option value="{i}">{name.title()}</option>' for i, name in enumerate(TABLES)
    )
    template = Path(__file__).with_name("items.html")
    page = template.read_text().replace("<!--categories-->", options)
    (output / "index.html").write_text(page.replace("<!--cards-->", "\n".join(cards)))


def build(output, edits=None, tables=None, masters=ART):
    paths = overrides(edits)
    labels = {}
    if tables:
        for category, name in enumerate(TABLES):
            data = json.loads((tables / f"{name}.json").read_text())
            labels.update({(category, i): row["name"] for i, row in enumerate(data)})
    entries = {"mod.toml": (ART / "illustrated-items.toml").read_bytes()}
    rows = []
    (output / "source").mkdir(parents=True)
    for category, name, ids in SHEETS:
        svg = masters / f"{name}.svg"
        shutil.copyfile(svg, output / "source" / svg.name)
        for cell, title, image in sheet_cells(svg, ids):
            item = ids[cell]
            key = f"{category}/{item}.png"
            if key in paths:
                image = override_image(paths[key])
            if not cutout(image).getbbox():
                raise ValueError(f"Empty icon after alpha test at {key}")
            member = f"media/items/{key}"
            target = output / member
            target.parent.mkdir(parents=True, exist_ok=True)
            image.save(target, compress_level=9)
            entries[member] = target.read_bytes()
            rows.append(
                {
                    "category": category,
                    "id": item,
                    "name": labels.get((category, item), title),
                    "source": f"source/{svg.name}",
                    "cell": cell,
                    "path": member,
                    "edited": key in paths,
                }
            )
    rows.sort(key=lambda r: (r["category"], r["id"]))
    (output / "index.json").write_text(json.dumps(rows, indent=2) + "\n")
    write_gallery(output, rows)
    pack = output / "illustrated-items.pk4"
    write_pack(pack, entries)
    return pack


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "output", type=Path, help="Fresh folder for the archive and offline browser"
    )
    parser.add_argument(
        "--edits",
        type=Path,
        help="Optional 32×32 RGBA PNG overrides in CATEGORY/ID.png",
    )
    parser.add_argument(
        "--tables", type=Path, help="Optional decoded item tables for retail labels"
    )
    parser.add_argument(
        "--masters", type=Path, default=ART, help="SVG master directory"
    )
    args = parser.parse_args()
    print(build(args.output, args.edits, args.tables, args.masters))


if __name__ == "__main__":
    main()
