"""Reconstruct native texels at 4× while keeping the original coverage separate."""

import numpy as np
from PIL import Image, ImageFilter

from texture_pack import padded_pixels


def edge_colors(source: Image.Image) -> Image.Image:
    """Fill hidden RGB before filtering so cutouts cannot introduce dark halos."""
    alpha = source.getchannel("A")
    if alpha.getextrema()[0] == 255:
        return source.convert("RGB")
    pixels = Image.new("RGBA", source.size)
    pixels.paste(source, mask=alpha)
    _, _, data = padded_pixels(*pixels.size, pixels.tobytes())
    return Image.frombytes("RGB", source.size, data)


def _scale2x(pixels: np.ndarray) -> np.ndarray:
    """A matching adjacent pair can round a corner unless opposite neighbors agree."""
    border = np.pad(pixels, 1, mode="edge")
    top, bottom = border[:-2, 1:-1], border[2:, 1:-1]
    left, right = border[1:-1, :-2], border[1:-1, 2:]
    turn = (top != bottom) & (left != right)
    output = np.empty(tuple(2 * n for n in pixels.shape), pixels.dtype)
    for y, row in enumerate((top, bottom)):
        for x, column in enumerate((left, right)):
            output[y::2, x::2] = np.where(turn & (column == row), row, pixels)
    return output


def remaster(image: Image.Image) -> Image.Image:
    """Scale whole palette entries so channels never come from different pixels."""
    pixels = np.asarray(image.convert("RGBA")).view(np.uint32)[:, :, 0]
    result = _scale2x(_scale2x(pixels))
    return Image.frombytes("RGBA", result.shape[::-1], result.tobytes()).convert("RGB")


def hd(image: Image.Image) -> Image.Image:
    """Limit Lanczos overshoot to the four native neighbors of each sample."""
    size = tuple(4 * n for n in image.size)
    sample = np.asarray(image.resize(size, Image.Resampling.LANCZOS))
    rgb = np.pad(np.asarray(image), ((1, 1), (1, 1), (0, 0)), mode="edge")
    corners = (rgb[:-1, :-1], rgb[1:, :-1], rgb[:-1, 1:], rgb[1:, 1:])

    def limit(values):
        # The first sample center lies 3/8 px to the left of the first native center.
        return values.repeat(4, axis=0).repeat(4, axis=1)[2:-2, 2:-2]

    low = limit(np.minimum.reduce(corners))
    high = limit(np.maximum.reduce(corners))
    return Image.fromarray(np.clip(sample, low, high))


def lettering(image: Image.Image) -> Image.Image:
    """Resolve the glyph's corners first and soften only their subpixel steps."""
    contours = remaster(image).filter(ImageFilter.GaussianBlur(radius=0.72))
    return Image.blend(contours, hd(image), 0.28)
