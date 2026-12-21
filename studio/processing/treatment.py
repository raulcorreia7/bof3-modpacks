"""Shared 4× transformations for separate render draws and trimmed animation cells."""

import numpy as np
from PIL import Image

from ..build import INTERFACE
from ..styles import EDITIONS
from .filters import FILTERS
from .networks import DEFAULT_COMFY, DEFAULT_MODELS, MODELS, Network
from .reconstruct import edge_colors, hd, remaster
from .rework import Rework


def _corner_weights(padded):
    """Transfer bilinear weight toward the closer diagonal of each 2×2 cell."""
    nw, ne = padded[:-1, :-1], padded[:-1, 1:]
    sw, se = padded[1:, :-1], padded[1:, 1:]
    main = np.abs(nw - se).max(axis=2, keepdims=True)
    cross = np.abs(ne - sw).max(axis=2, keepdims=True)
    bias = np.clip(1.5 * (cross - main) / (main + cross + 10), -1, 1)
    # The outer scale never exceeds 1/4. Both corrections keep every
    # coefficient nonnegative, so sharp outlines cannot ring.
    difference = nw + se - ne - sw
    return (
        difference * (0.25 + np.where(bias > 0, 0.75 * bias, 0.25 * bias)),
        difference * (-0.25 + np.where(bias < 0, 0.75 * bias, 0.25 * bias)),
    )


def revamp(image, group):
    """Keep the central 2×2 samples and smooth only the perimeter at 4×."""
    if image.mode != "RGB":
        # A partial STP texel still stores full RGB. Preblending against
        # black would darken it before the game applies its own transparency.
        rgba = image.convert("RGBA")
        rgba.putalpha(rgba.getchannel("A").point([0] + [255] * 255))
        image = edge_colors(rgba)
    padded = np.pad(
        np.asarray(image, np.float32), ((1, 1), (1, 1), (0, 0)), mode="edge"
    )
    center = padded[1:-1, 1:-1]
    north, south = padded[:-2, 1:-1] - center, padded[2:, 1:-1] - center
    west, east = padded[1:-1, :-2] - center, padded[1:-1, 2:] - center
    main, cross = _corner_weights(padded)
    nw = north + west + main[:-1, :-1]
    ne = north + east + cross[:-1, 1:]
    sw = south + west + cross[1:, :-1]
    se = south + east + main[1:, 1:]

    # Each edge contributes twice and each corner once. Bound the mean
    # change of all 16 samples using one factor for all three channels.
    budget = 3 if group in INTERFACE and group != "portraits" else 5
    drift = np.abs(2 * (north + south + west + east) + nw + ne + sw + se).max(
        axis=2, keepdims=True
    )
    scale = np.minimum(0.25, (16 * budget) / np.maximum(drift, 1))
    out = np.empty((image.height, 4, image.width, 4, 3), dtype=np.uint8)
    out[:, 1:3, :, 1:3] = center[:, None, :, None]
    for i, edge in ((0, north), (3, south)):
        out[:, i, :, 1:3] = np.rint(center + edge * scale)[:, :, None]
    for i, edge in ((0, west), (3, east)):
        out[:, 1:3, :, i] = np.rint(center + edge * scale)[:, None]
    for i, j, corner in ((0, 0, nw), (0, 3, ne), (3, 0, sw), (3, 3, se)):
        out[:, i, :, j] = np.rint(center + corner * scale)
    return Image.fromarray(out.reshape(4 * image.height, 4 * image.width, 3))


def bicubic(image):
    # ComfyUI ImageScaleBy uses half-pixel sample centers and a=-0.75 cubic weights.
    try:
        import torch
    except ModuleNotFoundError as error:
        if error.name != "torch":
            raise
        return portable_bicubic(image)

    with torch.inference_mode():
        pixels = (
            torch.from_numpy(np.array(image)).permute(2, 0, 1).unsqueeze(0).float()
            / 255
        )
        data = torch.nn.functional.interpolate(
            pixels, scale_factor=4, mode="bicubic", align_corners=False
        )
        return Image.fromarray(
            data[0].clamp(0, 1).mul(255).byte().permute(1, 2, 0).numpy()
        )


# Keys cubic kernel (a = -3/4) sampled at the four half-pixel offsets
# -3/8, -1/8, 1/8 and 3/8. All coefficients are exact binary fractions.
_CUBIC = (
    np.array(
        [
            [-135, 873, 1535, -225],
            [-21, 235, 1981, -147],
            [-147, 1981, 235, -21],
            [-225, 1535, 873, -135],
        ],
        dtype=np.float32,
    )
    / 2048
)


def _cubic_rows(padded):
    """Emit the four phases for an axis padded by two samples on each side."""
    count = len(padded) - 4
    for phase, weights in enumerate(_CUBIC):
        start = phase // 2
        taps = padded[start : start + count + 3]
        # Match the CPU Torch kernel's accumulation order. A double product
        # and a single rounding on add replay a fused float32 multiply-add.
        values = taps[1 : count + 1] * weights[1]
        for tap in (0, 2, 3):
            product = np.multiply(
                taps[tap : tap + count], weights[tap], dtype=np.float64
            )
            np.add(product, values, out=values)
        yield values


def portable_bicubic(image: Image.Image) -> Image.Image:
    """Replay the 4× Torch RGB pass on local machines without Torch."""
    width, height = image.size
    pixels = np.asarray(image, dtype=np.float32) / 255
    padded = np.pad(pixels, ((2, 2), (2, 2), (0, 0)), mode="edge")
    output = np.empty((height * 4, width * 4, 3), dtype=np.uint8)
    # Bound intermediate memory for large uploads. Carry two rows on each
    # side so strips interpolate the same neighbors at every internal seam.
    for top in range(0, height, 64):
        bottom = min(height, top + 64)
        strip = padded[top : bottom + 4]
        wide = np.empty((len(strip), width * 4, 3), dtype=np.float32)
        for i, values in enumerate(_cubic_rows(strip.swapaxes(0, 1))):
            wide[:, i::4] = values.swapaxes(0, 1)
        for i, values in enumerate(_cubic_rows(wide)):
            values.clip(0, 1, out=values)
            output[top * 4 + i : bottom * 4 : 4] = values * 255
    return Image.fromarray(output)


def faithful(image):
    size = tuple(4 * n for n in image.size)
    return Image.blend(
        image.resize(size, Image.Resampling.NEAREST),
        image.resize(size, Image.Resampling.BICUBIC),
        0.70,
    )


def lanczos(image):
    return image.resize(tuple(4 * n for n in image.size), Image.Resampling.LANCZOS)


CPU = {
    **FILTERS,
    "hd": hd,
    "remaster": remaster,
    "lanczos": lanczos,
    "faithful": faithful,
    "bicubic": bicubic,
}


class Treatment:
    def __init__(self, edition, comfy=DEFAULT_COMFY, models=DEFAULT_MODELS):
        if edition not in EDITIONS:
            raise ValueError(f"Unknown treatment {edition}")
        self.edition = edition
        self.network = None
        if edition in MODELS:
            self.network = Network(edition, comfy, models)
        elif edition == "rework":
            self.network = Rework(comfy, models)

    def render(self, images, group):
        if self.edition == "revamp":
            return {k: revamp(im, group) for k, im in images.items()}
        sources = {
            k: im if im.mode == "RGB" else edge_colors(im) for k, im in images.items()
        }
        interface = group in INTERFACE
        if self.network is not None:
            return self.network.render(sources, group, interface)
        scale = CPU[self.edition]
        return {k: scale(im) for k, im in sources.items()}
