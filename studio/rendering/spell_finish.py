"""Prepare the Revamp Inferno seam correction for direct casts 93 and 195."""

import argparse
import hashlib
from pathlib import Path

import numpy as np
from PIL import Image

from ..processing.treatment import revamp

INFERNO = "130x192-55d8abc747d883f6"
# Decoded RGBA from the USA original, independent of PNG compression.
SOURCE = "bc5b5ad5b586899375f026d9b68a719456f3d93730e7aa4891d9b3ebed7d4084"


def finish(source):
    """Soften only the lower edge of the additive flame column."""
    pixels = np.array(revamp(source, "spells"))
    # BMagic_InfernoFlameSparkDraw ends its 191-row quad at full brightness.
    # Fade over 15 native rows and leave the last two dark for UV sampling.
    # Black adds no light. Enhanced retains the original STP and coverage.
    y = np.arange(len(pixels), dtype=np.float32) / 4
    t = np.clip((189 - y) / 15, 0, 1)
    gain = t * t * (3 - 2 * t)
    return Image.fromarray(np.rint(pixels * gain[:, None, None]).astype(np.uint8))


def generate(root: Path, output: Path) -> Path:
    name = f"{INFERNO}.png"
    paths = list((root / "originals").glob(f"faithful-spells-*/{name}"))
    if len(paths) != 1:
        raise ValueError(f"Expected one original Inferno draw {name}")
    with Image.open(paths[0]) as image:
        source = image.convert("RGBA")
    if (
        source.size != (130, 192)
        or hashlib.sha256(source.tobytes()).hexdigest() != SOURCE
    ):
        raise ValueError("Unexpected Inferno source pixels")
    dest = output / "edits" / name
    dest.parent.mkdir(parents=True, exist_ok=True)
    finish(source).save(dest)
    return dest


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    print(generate(args.root, args.output))


if __name__ == "__main__":
    main()
