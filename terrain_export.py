# SPDX-License-Identifier: LicenseRef-MITNC-1.0
"""Write 4x transparent PNG layers and self-contained glTF 2.0 terrain files."""

import argparse
import json
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from PIL import Image


def export(source, output, area):
    from bof3_remaster.glb import read_glb, retexture_drawable_glb

    folder = output / area
    folder.mkdir()
    layers = {}
    for path in sorted((source / area).glob("*.png")):
        _, x, _, row = path.stem.split("-")
        with Image.open(path) as original:
            sharp = original.resize((1024, 1024), Image.Resampling.NEAREST)
            smooth = original.resize(sharp.size, Image.Resampling.BICUBIC)
        result = Image.blend(sharp, smooth, 0.7)
        result.putalpha(sharp.getchannel("A"))
        result.save(folder / path.name, compress_level=3)
        layers[f"{x}-256_0-{row}"] = folder / path.name
    src = source / area / f"{area}.glb"
    dest = folder / src.name
    stats = retexture_drawable_glb(src, dest, layers, extras={"texture_scale": 4})
    original_doc, original_data = read_glb(src)
    doc, data = read_glb(dest)
    size = original_doc["asset"]["extras"]["bof3"]["geometry_bytes"]
    if stats["swapped"] != len(doc["images"]) or data[:size] != original_data[:size]:
        raise ValueError(f"Geometry or texture mismatch for {area}")
    return {
        "area": area,
        "file": f"{area}/{dest.name}",
        "bytes": stats["bytes"],
        "layers": stats["swapped"],
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("remaster", "source", "output"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    sys.path.insert(0, str(args.remaster.resolve() / "src"))
    args.output.mkdir(parents=True)
    records = json.loads((args.source / "maps.json").read_text())
    with ThreadPoolExecutor(6) as pool:
        results = list(
            pool.map(lambda row: export(args.source, args.output, row["area"]), records)
        )
    (args.output / "index.json").write_text(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
