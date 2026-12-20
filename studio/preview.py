"""Decode the shipped PNGs with original coverage for offline comparisons."""

import sys
import zipfile
from pathlib import Path

from PIL import Image


def render(root):
    for pack in sorted((root / "editions/faithful/packs").glob("faithful-*.pk4")):
        folder = root / "editions/faithful/upscaled" / pack.stem
        with zipfile.ZipFile(pack) as archive:
            for name in archive.namelist():
                if not name.startswith("media/render/"):
                    continue
                folder.mkdir(parents=True, exist_ok=True)
                file = Path(name).name
                with (
                    Image.open(root / "originals" / pack.stem / file) as source,
                    archive.open(name) as stream,
                    Image.open(stream) as image,
                ):
                    if image.size != tuple(n * 4 for n in source.size):
                        raise ValueError(name)
                    preview = image.convert("RGB")
                    preview.putalpha(
                        source.getchannel("A").resize(
                            image.size, Image.Resampling.NEAREST
                        )
                    )
                    preview.save(folder / file, compress_level=1)


if __name__ == "__main__":
    render(Path(sys.argv[1]))
