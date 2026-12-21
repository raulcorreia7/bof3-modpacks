"""Fit a single image to an existing Enhanced key, keeping the pack beneath transparent paint."""

import argparse
import zipfile
from io import BytesIO
from pathlib import Path

from PIL import Image, ImageOps

from .textures import dimensions, index_packs


def read_paint(source: Path, target: tuple[int, int]) -> Image.Image:
    width, height = target
    with Image.open(source, formats=("PNG", "WEBP", "TIFF", "JPEG")) as image:
        if getattr(image, "n_frames", 1) != 1:
            raise ValueError("Choose one frame before importing")
        oriented = ImageOps.exif_transpose(image)
        if oriented.width * height != oriented.height * width:
            raise ValueError(
                f"Crop or pad the source to the {width} by {height} aspect ratio"
            )
        return oriented.convert("RGBA").resize(target, Image.Resampling.BICUBIC)


def import_image(packs: Path, key: str, source: Path, edits: Path) -> Path:
    pack = index_packs(packs).get(key)
    if pack is None:
        raise ValueError(f"Unmapped texture {key}")
    with zipfile.ZipFile(pack) as archive:
        return paint(archive, key, source, edits)


def paint(archive: zipfile.ZipFile, key: str, source: Path, edits: Path) -> Path:
    """Apply one paint layer using a shared open owner archive."""
    width, height = dimensions(key)
    target = (4 * width, 4 * height)
    paint = read_paint(source, target)

    with (
        archive.open(f"media/render/{key}.png") as stream,
        Image.open(stream) as base,
    ):
        if base.size != target:
            raise ValueError(f"Invalid pack image size for {key}")
        # Enhanced restores the original PS1 coverage and blend bits at draw time.
        result = Image.composite(
            paint.convert("RGB"), base.convert("RGB"), paint.getchannel("A")
        )
    encoded = BytesIO()
    result.save(encoded, format="PNG")
    edits.mkdir(parents=True, exist_ok=True)
    output = edits / f"{key}.png"
    with output.open("xb") as file:
        file.write(encoded.getbuffer())
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("packs", type=Path)
    parser.add_argument("key")
    parser.add_argument("source", type=Path)
    parser.add_argument("edits", type=Path)
    args = parser.parse_args()
    print(import_image(args.packs, args.key, args.source, args.edits))


if __name__ == "__main__":
    main()
