"""Deterministic 4× reconstructions of coverage-padded, native RGB texels."""

import numpy as np
from PIL import Image, ImageFilter


def _rgb(samples):
    return Image.fromarray(np.rint(samples).clip(0, 255).astype(np.uint8))


def _size(image):
    return image.width * 4, image.height * 4


def _corners(image):
    p = np.pad(
        np.asarray(image, dtype=np.float32), ((1, 1), (1, 1), (0, 0)), mode="edge"
    )
    return p[:-1, :-1], p[:-1, 1:], p[1:, :-1], p[1:, 1:]


def _expand(values):
    """Align the four subpixels of a cell around the midpoint of two texels."""
    return values.repeat(4, axis=0).repeat(4, axis=1)[2:-2, 2:-2]


def contours(image: Image.Image) -> Image.Image:
    """Triangulate each cell along its more continuous color diagonal."""
    a, b, c, d = _corners(image)
    main = np.abs(a - d).sum(axis=2)
    cross = np.abs(b - c).sum(axis=2)
    # Near ties and low contrast fall back to a bilinear surface. The two
    # triangles add a tent-shaped correction, zero at all four cell edges.
    confidence = (cross - main) / (main + cross + 12.0)
    correction = (a + d - b - c) * confidence[..., None]
    y, x = np.mgrid[0:4, 0:4].astype(np.float32) * 0.25 + 0.125
    tent = np.minimum(x, y) - x * y
    weights = np.where(
        (confidence > 0)[:, None, :, None], tent[:, None, :], tent[::-1, None, :]
    )
    weights = weights.reshape(4 * a.shape[0], 4 * a.shape[1])[2:-2, 2:-2]
    base = np.asarray(image.resize(_size(image), Image.Resampling.BILINEAR))
    return _rgb(base + _expand(correction) * weights[..., None])


def fusion(image: Image.Image) -> Image.Image:
    """Recombine fine and medium luminance bands with a smooth color field."""
    size = _size(image)
    base = np.asarray(image.resize(size, Image.Resampling.BICUBIC), dtype=np.float32)
    luma = image.convert("L")
    fine = np.asarray(luma, dtype=np.float32)
    middle = np.asarray(luma.filter(ImageFilter.GaussianBlur(0.85)), dtype=np.float32)
    coarse = np.asarray(luma.filter(ImageFilter.GaussianBlur(2.1)), dtype=np.float32)
    # Suppress the smallest fluctuations and cap gain on strong transitions.
    detail = fine - middle
    micro = detail * (np.abs(detail) / (np.abs(detail) + 6.0))
    detail = np.clip(0.32 * micro, -10, 10) + np.clip(0.22 * (middle - coarse), -8, 8)
    band = np.asarray(Image.fromarray(detail).resize(size, Image.Resampling.BICUBIC))
    return _rgb(base + band[..., None])


def ink(image: Image.Image) -> Image.Image:
    """Narrow the antialias region across strong palette boundaries."""
    size = _size(image)
    nearest = np.asarray(image.resize(size, Image.Resampling.NEAREST), dtype=np.float32)
    smooth = np.asarray(image.resize(size, Image.Resampling.BILINEAR), dtype=np.float32)
    residual = smooth - nearest
    # A single RGB distance controls all channels, preserving hue on the ramp.
    distance2 = np.einsum("ijk,ijk->ij", residual, residual)
    mix = 0.24 + 0.76 * (144 / (144 + distance2))
    return _rgb(nearest + mix[..., None] * residual)


def _mean(values):
    p = np.pad(values, ((1, 1), (1, 1), (0, 0)), mode="edge")
    rows = p[2:] + p[1:-1] + p[:-2]
    return (rows[:, 2:] + rows[:, 1:-1] + rows[:, :-2]) / 9


def silk(image: Image.Image) -> Image.Image:
    """Self-guided filtering with shared RGB variance, then bicubic sampling."""
    source = np.asarray(image, dtype=np.float32)
    mean = _mean(source)
    variance = (_mean(source * source) - mean * mean).mean(axis=2, keepdims=True)
    weight = variance / (variance + 11**2)
    # Average overlapping local regressions, including at the atlas borders.
    filtered = _mean(weight) * source + _mean((1 - weight) * mean)
    return _rgb(filtered).resize(_size(image), Image.Resampling.BICUBIC)


def clarity(image: Image.Image) -> Image.Image:
    """Two bounded Van Cittert iterations undo the enlargement blur."""
    size = _size(image)
    estimate = image.resize(size, Image.Resampling.BICUBIC)
    target = np.asarray(estimate, dtype=np.int16)
    corners = _corners(image)
    low = _expand(np.minimum.reduce(corners).astype(np.uint8))
    high = _expand(np.maximum.reduce(corners).astype(np.uint8))
    for _ in range(2):
        blurred = np.asarray(
            estimate.filter(ImageFilter.GaussianBlur(1.35)), dtype=np.int16
        )
        residual = np.rint(0.65 * (target - blurred)).clip(-12, 12).astype(np.int16)
        values = np.asarray(estimate) + residual
        estimate = Image.fromarray(np.clip(values, low, high).astype(np.uint8))
    return estimate


FILTERS = {
    "contours": contours,
    "fusion": fusion,
    "ink": ink,
    "silk": silk,
    "clarity": clarity,
}
