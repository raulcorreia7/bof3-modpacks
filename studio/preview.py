"""Decode the shipped PNGs with original coverage for offline comparisons."""

import argparse
import zipfile
from pathlib import Path

from PIL import Image

from pack_writer import iter_packs

from .sources import dimensions
from .styles import EDITIONS, edition_root


def preview_alpha(archive, key, original, size):
    mask = f"media/coverage/{key}.png"
    try:
        stream = archive.open(mask)
    except KeyError:
        with Image.open(original) as source:
            if size != (source.width * 4, source.height * 4):
                raise ValueError(f"Original dimensions mismatch for {key}") from None
            alpha = source.convert("RGBA").getchannel("A")
            return alpha.resize(size, Image.Resampling.NEAREST)
    with stream, Image.open(stream) as coverage:
        if coverage.size != size or coverage.mode != "L":
            raise ValueError(f"Invalid coverage for {key}")
        return coverage.point(lambda value: 255 if value >= 128 else 0)


def render(root, edition="faithful"):
    base = edition_root(root, edition)
    for pack in iter_packs(base / "packs", f"{edition}-"):
        folder = base / "upscaled" / pack.stem
        with zipfile.ZipFile(pack) as archive:
            for name in archive.namelist():
                if not name.startswith("media/render/"):
                    continue
                folder.mkdir(parents=True, exist_ok=True)
                file = Path(name).name
                native = pack.stem.replace(f"{edition}-", "faithful-", 1)
                source = root / "originals" / native / file
                size = tuple(n * 4 for n in dimensions(Path(file).stem))
                with archive.open(name) as stream, Image.open(stream) as image:
                    if image.size != size:
                        raise ValueError(name)
                    preview = image.convert("RGB")
                    preview.putalpha(
                        preview_alpha(archive, Path(file).stem, source, size)
                    )
                    preview.save(folder / file, compress_level=1)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--edition", choices=EDITIONS, default="faithful")
    args = parser.parse_args()
    render(args.root, args.edition)


if __name__ == "__main__":
    main()
