"""Reconstruct missing render inputs for studio.extend from verified poses.

Output owns only unindexed keys. Keep the folder as permanent source material
when extending a project. index.json lists all owners, including existing packs.
"""

import argparse
import hashlib
from collections import Counter
from pathlib import Path

from PIL import Image

from .character_packs import (
    Catalog,
    book,
    compose,
    json_bytes,
    key_for,
    read,
    render_bytes,
)


def visible(source, frames, i, tag):
    for step, n in enumerate(range(tag["from"], tag["to"] + 1)):
        cells = list(source.cells(i, step))
        with Image.open(frames / f"{n:04}.png") as image:
            rgba = image.convert("RGBA")
        pixels, owners = compose(cells, rgba.size)
        if pixels.tobytes() != rgba.tobytes():
            raise ValueError(f"{frames}/{n:04}.png differs from decoded cells")
        for j, c in enumerate(cells):
            h, w = c.pixels.shape[:2]
            if c.skipped or not (owners[c.y : c.y + h, c.x : c.x + w] == j).any():
                continue
            for kind, img in c.variants():
                raw = img.tobytes()
                key, sha = key_for(w, h, raw)
                yield key, sha, raw, w, h, n, kind


def write_source(path, captures, meta, raw):
    key = meta["id"]
    for folder in captures:
        capture = folder / (key + ".bin")
        if capture.is_file():
            observed = read(capture.with_suffix(".json"))
            if capture.read_bytes() != raw or observed["id"] != key:
                raise ValueError(f"Different captured data for {key}")
            meta.update(
                {
                    field: observed[field]
                    for field in ("page_x", "page_y", "bpp", "clut")
                }
            )
            meta["observed"] = True
            break
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(raw)
    path.with_suffix(".json").write_bytes(json_bytes(meta))


def build(root, output, captures=()):
    catalog = Catalog(root)
    existing = {row["id"]: row for row in read(root / "originals/textures.json")}
    records = {}
    totals = Counter()
    output.mkdir(parents=True)
    # A shared cell has exactly one owner even if the same script appears in
    # another group. Use stable bank order for reproducible packaging.
    for folder, sheet in sorted(catalog.sheets.items()):
        group = {"Enemies": "enemies", "Dragon forms": "forms"}.get(
            sheet["group"], "heroes"
        )
        source, _, frames = book(root, catalog, folder)
        for i, tag in enumerate(sheet["animations"]):
            for key, sha, raw, w, h, n, kind in visible(source, frames, i, tag):
                if key not in records:
                    native = kind == "key"
                    row = existing.get(key)
                    if row:
                        if row["source_sha256"] != sha:
                            raise ValueError(f"Inconsistent original {key}")
                        owner = row["pack"]
                        totals["indexed"] += 1
                    else:
                        owner = group
                        # GPU atlas locations are draw-specific. Never guess a
                        # page or CLUT from a script reference.
                        meta = {
                            "id": key,
                            "width": w,
                            "height": h,
                            "bpp": 1,
                            "page_x": -1,
                            "page_y": -1,
                            "clut": -1,
                            "observed": False,
                            "actorSource": f"{folder}:{n}",
                            "palette": "native" if native else "battle",
                        }
                        data = render_bytes(raw)
                        if hashlib.sha256(data).hexdigest() != sha:
                            raise ValueError(f"Render encoding mismatch {key}")
                        write_source(
                            output / group / (key + ".bin"), captures, meta, data
                        )
                        totals[group] += 1
                        totals["native" if native else "battle"] += 1
                        totals["captured"] += int(meta["observed"])
                    records[key] = {"owner": owner, "sha256": sha, "characters": []}
                record = records[key]
                if record["sha256"] != sha:
                    raise ValueError(f"Conflicting source cells for {key}")
                if sheet["character"] not in record["characters"]:
                    record["characters"].append(sheet["character"])
    totals["total"] = len(records)
    (output / "index.json").write_bytes(
        json_bytes({"version": 1, "counts": totals, "draws": records})
    )
    return dict(totals)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument(
        "--capture",
        action="append",
        default=[],
        type=Path,
        help="Directory of Enhanced .bin + .json captures for byte verification",
    )
    args = parser.parse_args()
    print(build(args.root, args.output, args.capture))


if __name__ == "__main__":
    main()
