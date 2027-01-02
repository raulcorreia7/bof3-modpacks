"""Export native-size palette-match masks for inspection. Enhanced computes its own light mask."""

import argparse
import json
import tomllib
import zipfile
from pathlib import Path

import numpy as np
from PIL import Image

from pack_writer import resolve_pack

from .build import INTERFACE


def palette_key(color: int) -> int:
    # Match the rounding and channel order in Enhanced's PaletteKeys.
    channels = [((color >> shift & 255) * 31 + 127) // 255 for shift in (16, 8, 0)]
    return channels[0] | channels[1] << 5 | channels[2] << 10


def mask_for(image: Image.Image, lookup: np.ndarray) -> np.ndarray:
    rgba = np.asarray(image.convert("RGBA"), dtype=np.uint16)
    # The original PNG channels are bit-expanded RGB555 values.
    red, green, blue, alpha = rgba.transpose(2, 0, 1)
    words = (red >> 3) | ((green >> 3) << 5) | ((blue >> 3) << 10)
    return lookup[words] & (alpha != 0)


def export(root: Path, profile: Path, output: Path):
    with zipfile.ZipFile(profile) as archive:
        settings = tomllib.loads(archive.read("profile.toml").decode())
    colors = settings["display"]["atmosphere"]["glow_colors"]
    lookup = np.zeros(32768, dtype=bool)
    lookup[[palette_key(color) for color in colors]] = True
    originals = root / "originals"
    sources = json.loads((originals / "textures.json").read_text())
    output.mkdir(parents=True)
    records = []
    scanned = 0
    for source in sources:
        pack, key = source["pack"], source["id"]
        if pack.split("-")[1] in INTERFACE:
            continue
        scanned += 1
        path = Path(pack) / f"{key}.png"
        with Image.open(originals / path) as image:
            mask = mask_for(image, lookup)
        count = int(mask.sum())
        if not count:
            continue
        (output / pack).mkdir(exist_ok=True)
        Image.fromarray(mask).convert("L").save(output / path)
        records.append({"key": key, "png": path.as_posix(), "pixels": count})
    report = {
        "usage": "Preview only. White texels match original palette keys. Enhanced checks the active draw layer and lighting settings at runtime.",
        "profile": profile.name,
        "glow_colors": [f"#{color:06X}" for color in colors],
        "excluded_groups": sorted(INTERFACE),
        "scanned": scanned,
        "masks": records,
    }
    (output / "index.json").write_text(json.dumps(report, indent=2) + "\n")
    print(
        scanned,
        "textures scanned,",
        len(records),
        "masks,",
        sum(r["pixels"] for r in records),
        "matching texels",
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--profile", type=Path)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    default = resolve_pack(args.root / "editions/faithful/packs", "faithful-balanced")
    export(args.root, args.profile or default, args.output or args.root / "brightmaps")


if __name__ == "__main__":
    main()
