"""Generate an alternative set with restrained edge, color and lighting changes."""

import argparse
import json
import zipfile
from concurrent.futures import ProcessPoolExecutor
from functools import partial
from io import BytesIO
from pathlib import Path

from PIL import Image, ImageEnhance, ImageFilter

from faithful import catalog
from pack_writer import write_pack

from .build import INTERFACE
from .styles import TINTS, grade


def enhance(image, interface):
    # Suppress single-step palette noise while keeping flat regions uniform.
    if interface:
        return image.filter(
            ImageFilter.UnsharpMask(radius=1.6, percent=70, threshold=4)
        )
    smooth = image.filter(ImageFilter.GaussianBlur(radius=0.65))
    detail = smooth.filter(ImageFilter.UnsharpMask(radius=2.2, percent=62, threshold=5))
    color = ImageEnhance.Color(detail).enhance(1.075)
    return color.point(lambda x: x + 5 * (x / 127.5 - 1) * (1 - abs(x / 127.5 - 1)) * 3)


def convert(path, edition):
    dest = path.parents[2] / edition
    name = path.stem.replace("faithful-", edition + "-", 1)
    interface = name.split("-")[1] in INTERFACE
    entries = {}
    with zipfile.ZipFile(path) as archive:
        for member in archive.namelist():
            data = archive.read(member)
            if member == "mod.toml":
                data = data.replace(b"faithful-", (edition + "-").encode()).replace(
                    b"Faithful ", (edition.title() + " ").encode()
                )
            elif member == "profile.toml":
                data = data.replace(
                    b"[display.rendering]",
                    b'[display.rendering]\nprecise_geometry = true\nmotion_interpolation = "standard"',
                )
            else:
                folder = dest / "upscaled" / name
                folder.mkdir(parents=True, exist_ok=True)
                with Image.open(BytesIO(data)) as original:
                    image = enhance(original.convert("RGB"), interface)
                if not interface:
                    image = grade(image, edition)
                buffer = BytesIO()
                image.save(buffer, format="PNG", compress_level=4)
                data = buffer.getvalue()
                with Image.open(
                    path.parents[3] / "originals" / path.stem / Path(member).name
                ) as source:
                    image.putalpha(
                        source.getchannel("A").resize(
                            image.size, Image.Resampling.NEAREST
                        )
                    )
                image.save(folder / Path(member).name, compress_level=1)
            entries[member] = data
    write_pack(dest / "packs" / f"{name}.pk4", entries)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument(
        "edition", choices=("revamp", *TINTS), nargs="?", default="revamp"
    )
    args = parser.parse_args()
    packs = args.root / "editions/faithful/packs"
    output = args.root / "editions" / args.edition / "packs"
    output.mkdir(parents=True)
    records = json.loads((packs / "catalog.json").read_text())["packs"]
    with ProcessPoolExecutor(6) as pool:
        list(
            pool.map(
                partial(convert, edition=args.edition),
                [packs / row["file"] for row in records],
            )
        )
    catalog(output, args.edition)


if __name__ == "__main__":
    main()
