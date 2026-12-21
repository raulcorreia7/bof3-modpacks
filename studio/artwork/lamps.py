"""Generate native grayscale brightmaps only for reviewed USA render keys."""

import argparse
import json
from pathlib import Path

from PIL import Image

from ..textures import dimensions

CAMP = (
    "16x40-82ee3ee80f1141bd",
    "16x40-d3c3718176cd8b6d",
    "16x40-e22350f795961c7b",
)
LANTERNS = (
    *CAMP,
    "16x40-a5710c724b8b3ca7",
    "16x40-bc8719773b17a751",
    "16x40-c3b795706e278ec1",
    "15x39-8ab30e39e6c4bf6d",
    "15x39-cb6d7d16d7f86bfb",
    "15x39-e4620fb281c0adbd",
)
CANDLES = (
    "16x24-98a4e95accf1628d",
    "16x24-a5699e6ea20f499c",
    "16x24-fac28001ed42fceb",
    "16x24-84efc669f5e4f29e",
    "16x24-c7f95e81e3019c69",
    "16x24-dfbbdbd38b014730",
    "15x23-0e6ba5ba3bb25ede",
    "15x23-4b7c9f52fa46fd69",
    "15x23-ce03c4b4ccee7260",
)
SPARKS = (
    "24x16-b96e4502e87ff98f",
    "24x8-9654a18a1ca9cfe1",
    "32x16-b84e5e075534cf3c",
)


def mask_for(key, image):
    if key not in (*LANTERNS, *CANDLES, *SPARKS):
        raise ValueError(f"Unreviewed light source {key}")
    if image.size != dimensions(key) or image.mode != "RGBA":
        raise ValueError(f"Expected original RGBA image for {key}")
    mask = Image.new("L", image.size)
    if key in LANTERNS:
        # The trimmed variant drops only the last row and column.
        levels = ((0, 90), (45, 160), (160, 240), (180, 255), (150, 230), (0, 128))
        for y, (edge, core) in enumerate(levels, 24):
            for x, intensity in enumerate((edge, core, core, edge), 6):
                if image.getpixel((x, y))[3]:
                    mask.putpixel((x, y), intensity)
        return mask

    # The wax starts at row 8. Its white highlight must never emit.
    bounds = (5, 2, 10, 8) if key in CANDLES else (0, 0, *image.size)
    tile = image.crop(bounds)
    # The green channel follows the orange-to-white ramp in both effects.
    ramp = tile.getchannel("G")
    if key in SPARKS:
        ramp = ramp.point(lambda g: g // 2)
    mask.paste(ramp, bounds, tile.getchannel("A"))
    return mask


def export(root, output):
    originals = root / "originals"
    sources = {
        r["id"]: r for r in json.loads((originals / "textures.json").read_text())
    }
    folder = output / "brightmaps"
    folder.mkdir(parents=True)
    records = []
    groups = (
        (
            "lantern",
            LANTERNS,
            "Lantern sprite with a flame at x6–9, y24–29. The frame and glass stay dark.",
        ),
        (
            "candle",
            CANDLES,
            "Candle animation with an isolated flame above the wax at x5–9, y2–7.",
        ),
        (
            "spark",
            SPARKS,
            "Dauna starburst fragment in the six-color orange and white ramp, CLUT 0x7c0c.",
        ),
    )
    for kind, keys, evidence in groups:
        for key in keys:
            source = sources.get(key)
            if source is None:
                continue
            with Image.open(originals / source["pack"] / f"{key}.png") as image:
                mask = mask_for(key, image)
            if not mask.getbbox():
                raise ValueError(f"Empty mask for {key}")
            mask.save(folder / f"{key}.png")
            records.append(
                {
                    "key": key,
                    "kind": kind,
                    "pack": source["pack"],
                    "clut": hex(source["clut"]),
                    "evidence": evidence,
                    "verification": "Area 090 Vulkan replay"
                    if key in CAMP
                    else "Original sprite inspection",
                    "pixels": sum(mask.histogram()[1:]),
                }
            )
    (output / "index.json").write_text(json.dumps(records, indent=2) + "\n")
    return records


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    print(len(export(args.root, args.output)), "reviewed masks")


if __name__ == "__main__":
    main()
