"""Generate transparent 4x sprite frames while keeping timing, order and anchors."""

import argparse
import hashlib
import json
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from PIL import Image

from .sources import load_prepared


def frame_image(image):
    size = tuple(n * 4 for n in image.size)
    # Pillow resamples RGBA in premultiplied space to prevent black fringes.
    return image.resize(size, Image.Resampling.BICUBIC)


def process_sheet(source, output):
    name = source["bank"] + "-s" + str(source["section"])
    meta = json.loads(Path(source["json"]).read_text())
    folder = output / name
    folder.mkdir()
    rows = []
    cache = {}
    for i, record in enumerate(meta["frames"]):
        path = Path(source["frames_dir"]) / f"{i:04}.png"
        digest = hashlib.sha256(path.read_bytes()).digest()
        if digest not in cache:
            with Image.open(path) as frame:
                rgba = frame.convert("RGBA")
            x, y, right, bottom = rgba.getbbox() or (0, 0, 1, 1)
            key = path.name
            frame_image(rgba.crop((x, y, right, bottom))).save(
                folder / key, compress_level=2
            )
            cache[digest] = (key, x, y, *rgba.size)
        key, x, y, w, h = cache[digest]
        rows.append(
            {
                "file": key,
                "offset": [x * 4, y * 4],
                "size": [w * 4, h * 4],
                "duration": record["duration"],
                "name": record["filename"],
            }
        )
    doc = {
        "id": source["id"],
        "scale": 4,
        "frames": rows,
        "tags": meta["meta"]["frameTags"],
    }
    (folder / "frames.json").write_text(json.dumps(doc))
    return {
        "id": source["id"],
        "folder": name,
        "count": len(rows),
        "unique": len(cache),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("prepared", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True)
    records = load_prepared(args.prepared, "sprites")
    with ThreadPoolExecutor(6) as pool:
        sheets = list(
            pool.map(lambda row: process_sheet(row, args.output), records["sprites"])
        )
    (args.output / "index.json").write_text(json.dumps(sheets, indent=2))
    print(
        len(sheets), sum(r["count"] for r in sheets), sum(r["unique"] for r in sheets)
    )


if __name__ == "__main__":
    main()
