#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-MITNC-1.0
"""Deterministic legacy-to-modern companion PBR generator for Breath of Fire III packs.

Generates:
  - multi-scale Scharr tangent-space OpenGL (+Y) normal maps (`media/normals/<key>_n.png`)
  - material-classified linear ORM maps (`media/orm/<key>_orm.png`, R=AO, G=Rough, B=Metal)
  - chroma/spectral-gated linear emissive brightmaps (`media/emissive/<key>_e.png`)
  - SHA-256 deduplicated `pack.toml` and `materials.toml` (`schema = 1`)
  - Enhanced render-key paths for bound 4x inputs and optional deterministic ZIP/PK4

Uses Pillow/numpy automatically when installed, with a pure-Python zlib/struct PNG fallback
supporting 8-bit Grayscale, Grayscale+Alpha, RGB, RGBA, and Indexed (PLTE/tRNS) PNGs.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import re
import struct
import sys
import zipfile
import zlib
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from contextlib import ExitStack
from dataclasses import dataclass, replace
from io import BytesIO
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from pack_writer import write_pack
from texture_pack import write_texture_set
from tools.verify import PNG_SIGNATURE, png_size

FORBIDDEN_MOVIE_RE = re.compile(
    r"(?:opening.*60\s*fps|\.(?:mpg|mpeg|mp4|mkv|webm)$)",
    re.IGNORECASE,
)

# Material base profiles: (ao_base, roughness_base, metallic_base, normal_strength, emissive_gain)
MATERIAL_PROFILES: dict[str, tuple[float, float, float, float, float]] = {
    "stone": (0.86, 0.88, 0.02, 2.4, 0.0),
    "wood": (0.88, 0.78, 0.00, 2.1, 0.0),
    "foliage": (0.80, 0.72, 0.00, 1.6, 0.0),
    "water": (0.98, 0.08, 0.05, 1.1, 0.0),
    "metal": (0.94, 0.28, 0.88, 1.9, 0.0),
    "cloth": (0.90, 0.90, 0.00, 1.4, 0.0),
    "skin": (0.94, 0.62, 0.00, 1.2, 0.0),
    "crystal": (0.96, 0.34, 0.00, 1.8, 0.00),
    "emissive": (1.00, 0.35, 0.00, 1.0, 1.40),
    "ui": (1.0, 1.0, 0.0, 0.0, 0.0),
    "default": (0.90, 0.75, 0.05, 2.0, 0.25),
}

FILENAME_HINTS: tuple[tuple[str, tuple[str, ...]], ...] = (
    (
        "emissive",
        ("fire", "flame", "lava", "lantern", "glow", "spark", "torch", "lamp"),
    ),
    ("crystal", ("crystal", "chrysm", "gem", "mana", "prism")),
    (
        "metal",
        (
            "metal",
            "steel",
            "iron",
            "armor",
            "armour",
            "sword",
            "blade",
            "gold",
            "silver",
            "copper",
        ),
    ),
    ("water", ("water", "river", "ocean", "sea", "pond", "lake", "waterfall")),
    (
        "foliage",
        (
            "leaf",
            "leaves",
            "grass",
            "moss",
            "bush",
            "tree",
            "vine",
            "forest",
            "foliage",
            "canopy",
        ),
    ),
    ("wood", ("wood", "bark", "plank", "log", "timber", "crate", "barrel", "door")),
    (
        "stone",
        ("stone", "rock", "brick", "wall", "cobble", "cliff", "mine", "ruin", "tile"),
    ),
    (
        "cloth",
        ("cloth", "fabric", "cape", "cloak", "robe", "banner", "rug", "carpet", "sail"),
    ),
    ("skin", ("skin", "face", "portrait", "body")),
)

try:
    import numpy as _np  # type: ignore[import-not-found]
    from PIL import Image as _PILImage  # type: ignore[import-not-found]

    HAS_FAST_IMAGING = True
except ImportError:
    _np = None
    _PILImage = None
    HAS_FAST_IMAGING = False


RENDER_KEY = re.compile(r"(?:tex-)?([1-9][0-9]*)x([1-9][0-9]*)-[0-9a-f]{16}")
COMPANION_SUFFIXES = ("_n", "_orm", "_e", "_brightmap", "_normal", "_emissive")


@dataclass(frozen=True)
class Surface:
    lighting: str
    tangent_basis: str
    shadow_caster: bool


SURFACES = {
    "lights": Surface("emitter", "quad", False),
    "sprites": Surface("actor", "billboard", True),
    "effects": Surface("emissive", "quad", False),
    "terrain": Surface("ground", "uv", True),
    "models": Surface("raised", "mesh", True),
    "ui": Surface("unlit", "none", False),
}


def albedo_sources(input_dir: Path, output_dir: Path) -> list[Path]:
    if not input_dir.is_dir():
        raise FileNotFoundError(f"Input directory not found: {input_dir}")
    if output_dir.resolve().is_relative_to(input_dir.resolve()):
        raise ValueError("Keep output outside the source directory")

    sources = []
    companions = {"normals", "orm", "emissive", "brightmaps", "coverage"}
    for path in sorted(input_dir.rglob("*")):
        if not path.is_file():
            continue
        rel = path.relative_to(input_dir)
        if FORBIDDEN_MOVIE_RE.search(rel.as_posix()):
            raise ValueError(f"Forbidden movie asset in input directory: {rel}")
        if (
            path.suffix.lower() == ".png"
            and not path.stem.lower().endswith(COMPANION_SUFFIXES)
            and companions.isdisjoint(part.lower() for part in rel.parts[:-1])
        ):
            sources.append(path)
    return sources


def asset_class_for(path: Path) -> str:
    if not path.name:
        return "terrain"
    tokens = set(re.split("[^a-z0-9]+", path.with_suffix("").as_posix().lower()))
    if {"window", "frame"} <= tokens or tokens.intersection(
        {
            "ui",
            "hud",
            "menu",
            "font",
            "glyph",
            "dialog",
            "dialogue",
            "textbox",
            "text",
            "cursor",
            "border",
        }
    ):
        return "ui"
    for folder in path.parts[:-1]:
        if folder.lower() in SURFACES:
            return folder.lower()
    if tokens.intersection({"sprite", "actor", "npc", "enemy", "player"}):
        return "sprites"
    if tokens.intersection({"effect", "spell", "vfx", "aura", "spark"}):
        return "effects"
    if tokens.intersection({"light", "lantern", "lamp", "torch", "flame"}):
        return "lights"
    if tokens.intersection({"model", "mesh", "prop"}):
        return "models"
    return "terrain"


def render_key(path: Path, width: int, height: int, *, albedo: bool) -> str | None:
    match = RENDER_KEY.fullmatch(path.stem)
    if not match:
        return None
    native = tuple(map(int, match.groups()))
    if (width, height) != (4 * native[0], 4 * native[1]) and (
        albedo or (width, height) != native
    ):
        raise ValueError(
            f"{path}: expected 4x albedo or native/4x companions for {native}"
        )
    return path.stem


def emission_mask(rgb: bytearray) -> bytearray:
    """Enhanced samples red only. Retain the strength of green and blue emitters."""
    mask = bytearray(len(rgb))
    mask[0::3] = mask[1::3] = mask[2::3] = bytes(
        map(max, rgb[0::3], rgb[1::3], rgb[2::3])
    )
    return mask


def companion_paths(key: str) -> tuple[str, str, str]:
    bound = RENDER_KEY.fullmatch(key)
    return (
        f"media/normals/{key}{'' if bound else '_n'}.png",
        f"media/orm/{key}{'' if bound else '_orm'}.png",
        f"media/emissive/{key}_e.png",
    )


@dataclass(frozen=True)
class AssetResult:
    key: str
    sha256: str
    width: int
    height: int
    material_class: str
    sources: tuple[str, ...]
    render_path: str
    normal_path: str
    orm_path: str
    emissive_path: str
    asset_class: str
    normal_strength: float
    coverage_path: str | None
    emissive_gain: float

    @property
    def variant(self):
        return self.asset_class, self.material_class, self.emissive_gain


def clamp_byte(value: float) -> int:
    return max(0, min(255, round(value)))


def clamp01(value: float) -> float:
    return max(0.0, min(1.0, value))


def rgb_to_hsv(r: float, g: float, b: float) -> tuple[float, float, float]:
    """Convert normalized sRGB (0..1) to (hue_degrees [0..360), saturation, value)."""
    mx = max(r, g, b)
    mn = min(r, g, b)
    delta = mx - mn
    if delta == 0.0:
        return 0.0, 0.0, mx
    sat = delta / mx
    if mx == r:
        hue = 60.0 * (((g - b) / delta) % 6.0)
    elif mx == g:
        hue = 60.0 * (((b - r) / delta) + 2.0)
    else:
        hue = 60.0 * (((r - g) / delta) + 4.0)
    return hue, sat, mx


def rgba_sha256(width: int, height: int, rgba: bytes | bytearray) -> str:
    """Compute canonical SHA-256 digest of decoded RGBA pixels and dimensions."""
    return hashlib.sha256(struct.pack(">II", width, height) + bytes(rgba)).hexdigest()


def _paeth(a: int, b: int, c: int) -> int:
    p = a + b - c
    pa = abs(p - a)
    pb = abs(p - b)
    pc = abs(p - c)
    if pa <= pb and pa <= pc:
        return a
    if pb <= pc:
        return b
    return c


def read_png_pure(path: Path) -> tuple[int, int, bytearray]:
    """Read an 8-bit non-interlaced PNG into packed RGBA bytes using stdlib only."""
    return _decode_png(path.read_bytes(), path)


@dataclass(frozen=True)
class PbrParams:
    normal_strength: float | None = None
    luma_threshold: float = 0.62
    chroma_threshold: float = 0.38


@dataclass(frozen=True)
class ModernizeOptions:
    pack_id: str = "modern-pbr"
    name: str = "Modern PBR Pack"
    version: str = "1.0.0"
    pack_out: Path | None = None
    pbr: PbrParams = PbrParams()
    pure_python: bool = False
    asset_class: str | None = None
    check: bool = False


@dataclass(frozen=True)
class _PngHeader:
    width: int
    height: int
    bit_depth: int
    color_type: int
    interlace: int
    plte: bytes
    trns: bytes
    idat: bytes


def _parse_png_chunks(data: bytes, path: Path) -> _PngHeader:
    pos = 8
    width = height = bit_depth = interlace = 0
    color_type = -1
    plte = trns = b""
    idat_parts: list[bytes] = []
    while pos + 8 <= len(data):
        length = struct.unpack(">I", data[pos : pos + 4])[0]
        chunk_type = data[pos + 4 : pos + 8]
        chunk_end = pos + 8 + length
        if chunk_end + 4 > len(data):
            raise ValueError(f"Truncated PNG chunk {chunk_type!r} in {path}")
        payload = data[pos + 8 : chunk_end]
        pos = chunk_end + 4
        if chunk_type == b"IHDR":
            if length != 13:
                raise ValueError(f"Invalid IHDR length in {path}")
            width, height, bit_depth, color_type, comp, filt, interlace = struct.unpack(
                ">IIBBBBB", payload
            )
            if comp != 0 or filt != 0:
                raise ValueError(f"Unsupported PNG compression/filter in {path}")
        elif chunk_type == b"PLTE":
            plte = payload
        elif chunk_type == b"tRNS":
            trns = payload
        elif chunk_type == b"IDAT":
            idat_parts.append(payload)
        elif chunk_type == b"IEND":
            break
    return _PngHeader(
        width,
        height,
        bit_depth,
        color_type,
        interlace,
        plte,
        trns,
        b"".join(idat_parts),
    )


def _validate_png_header(hdr: _PngHeader, path: Path) -> int:
    if hdr.width <= 0 or hdr.height <= 0:
        raise ValueError(f"Invalid PNG dimensions in {path}")
    if hdr.interlace != 0:
        raise ValueError(
            f"Interlaced PNG is unsupported by pure-Python decoder: {path}"
        )
    if hdr.bit_depth != 8:
        raise ValueError(f"Only 8-bit PNG is supported by pure-Python decoder: {path}")
    channels_map = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}
    if hdr.color_type not in channels_map:
        raise ValueError(f"Unsupported PNG color type {hdr.color_type} in {path}")
    return channels_map[hdr.color_type]


def _unfilter_row(
    filt: int, row: bytearray, prev: bytearray, bpp: int, path: Path
) -> bytearray:
    stride = len(row)
    if filt == 0:
        return row
    if filt == 1:
        for i in range(bpp, stride):
            row[i] = (row[i] + row[i - bpp]) & 0xFF
        return row
    if filt == 2:
        for i in range(stride):
            row[i] = (row[i] + prev[i]) & 0xFF
        return row
    if filt == 3:
        for i in range(stride):
            left = row[i - bpp] if i >= bpp else 0
            row[i] = (row[i] + ((left + prev[i]) >> 1)) & 0xFF
        return row
    if filt == 4:
        for i in range(stride):
            left = row[i - bpp] if i >= bpp else 0
            up_left = prev[i - bpp] if i >= bpp else 0
            row[i] = (row[i] + _paeth(left, prev[i], up_left)) & 0xFF
        return row
    raise ValueError(f"Unsupported PNG row filter {filt} in {path}")


def _expand_row_to_rgba(
    row: bytearray, hdr: _PngHeader, out: bytearray, dst: int
) -> None:
    if hdr.color_type == 6:
        out[dst : dst + len(row)] = row
        return
    if hdr.color_type == 2:
        for x in range(hdr.width):
            si = x * 3
            rgb = row[si : si + 3]
            out[dst : dst + 3] = rgb
            out[dst + 3] = (
                0 if hdr.trns and struct.pack(">HHH", *rgb) == hdr.trns else 255
            )
            dst += 4
        return
    if hdr.color_type == 0:
        for x in range(hdr.width):
            g = row[x]
            out[dst : dst + 3] = (g, g, g)
            out[dst + 3] = 0 if hdr.trns and struct.pack(">H", g) == hdr.trns else 255
            dst += 4
        return
    if hdr.color_type == 4:
        for x in range(hdr.width):
            g, a = row[x * 2], row[x * 2 + 1]
            out[dst : dst + 4] = (g, g, g, a)
            dst += 4
        return
    for x in range(hdr.width):
        idx = row[x]
        pi = idx * 3
        has = pi + 2 < len(hdr.plte)
        out[dst : dst + 3] = hdr.plte[pi : pi + 3] if has else b"\x00\x00\x00"
        out[dst + 3] = hdr.trns[idx] if idx < len(hdr.trns) else 255
        dst += 4


def _decode_png(data: bytes, path: Path) -> tuple[int, int, bytearray]:
    if len(data) < 8 or data[:8] != PNG_SIGNATURE:
        raise ValueError(f"Not a valid PNG file: {path}")
    hdr = _parse_png_chunks(data, path)
    bpp = _validate_png_header(hdr, path)
    stride = hdr.width * bpp
    raw = zlib.decompress(hdr.idat)
    if len(raw) != hdr.height * (1 + stride):
        raise ValueError(f"Unexpected decompressed PNG size in {path}")
    rgba = bytearray(hdr.width * hdr.height * 4)
    prev = bytearray(stride)
    offset = 0
    for y in range(hdr.height):
        filt = raw[offset]
        row = _unfilter_row(
            filt, bytearray(raw[offset + 1 : offset + 1 + stride]), prev, bpp, path
        )
        offset += 1 + stride
        _expand_row_to_rgba(row, hdr, rgba, y * hdr.width * 4)
        prev = row
    return hdr.width, hdr.height, rgba


def _png_chunk(chunk_type: bytes, payload: bytes) -> bytes:
    crc = zlib.crc32(chunk_type)
    crc = zlib.crc32(payload, crc) & 0xFFFFFFFF
    return (
        struct.pack(">I", len(payload)) + chunk_type + payload + struct.pack(">I", crc)
    )


def encode_png_pure(
    width: int, height: int, pixels: bytes | bytearray, *, rgba: bool
) -> bytes:
    """Encode packed 8-bit RGB or RGBA bytes to a deterministic PNG byte stream."""
    return _encode_png(width, height, pixels, 4 if rgba else 3)


def _encode_png(
    width: int, height: int, pixels: bytes | bytearray, channels: int
) -> bytes:
    color_type = {1: 0, 3: 2, 4: 6}[channels]
    stride = width * channels
    if len(pixels) != height * stride:
        raise ValueError("Pixel buffer size does not match width/height/channels")
    raw = bytearray()
    for y in range(height):
        raw.append(0)  # Filter type None for canonical deterministic bytes.
        start = y * stride
        raw.extend(pixels[start : start + stride])
    ihdr = struct.pack(">IIBBBBB", width, height, 8, color_type, 0, 0, 0)
    idat = zlib.compress(bytes(raw), level=6)
    return (
        PNG_SIGNATURE
        + _png_chunk(b"IHDR", ihdr)
        + _png_chunk(b"IDAT", idat)
        + _png_chunk(b"IEND", b"")
    )


def load_rgba(
    path: Path | BytesIO, *, pure_python: bool = False
) -> tuple[int, int, bytearray]:
    if not pure_python and HAS_FAST_IMAGING:
        with _PILImage.open(path) as img:
            converted = img.convert("RGBA")
            width, height = converted.size
            return width, height, bytearray(converted.tobytes())
    if isinstance(path, BytesIO):
        return _decode_png(path.getvalue(), Path("packed.png"))
    return read_png_pure(path)


def encode_png(
    width: int,
    height: int,
    pixels: bytes | bytearray,
    *,
    rgba: bool,
    pure_python: bool = False,
) -> bytes:
    # Always use the canonical deterministic encoder so bytes match across Pillow/zlib builds.
    del pure_python
    return encode_png_pure(width, height, pixels, rgba=rgba)


def luma_grid(width: int, height: int, rgba: bytes | bytearray) -> list[float]:
    luma = [0.0] * (width * height)
    for i in range(width * height):
        base = i * 4
        r = rgba[base] / 255.0
        g = rgba[base + 1] / 255.0
        b = rgba[base + 2] / 255.0
        luma[i] = 0.2126 * r + 0.7152 * g + 0.0722 * b
    return luma


def _sample_clamped(
    grid: list[float], width: int, height: int, x: int, y: int
) -> float:
    cx = 0 if x < 0 else (width - 1 if x >= width else x)
    cy = 0 if y < 0 else (height - 1 if y >= height else y)
    return grid[cy * width + cx]


def _scharr_grad(
    grid: list[float], width: int, height: int, x: int, y: int, step: int
) -> tuple[float, float]:
    tl = _sample_clamped(grid, width, height, x - step, y - step)
    tc = _sample_clamped(grid, width, height, x, y - step)
    tr = _sample_clamped(grid, width, height, x + step, y - step)
    ml = _sample_clamped(grid, width, height, x - step, y)
    mr = _sample_clamped(grid, width, height, x + step, y)
    bl = _sample_clamped(grid, width, height, x - step, y + step)
    bc = _sample_clamped(grid, width, height, x, y + step)
    br = _sample_clamped(grid, width, height, x + step, y + step)
    gx = (3.0 * (tr - tl) + 10.0 * (mr - ml) + 3.0 * (br - bl)) / 16.0
    gy = (3.0 * (bl - tl) + 10.0 * (bc - tc) + 3.0 * (br - tr)) / 16.0
    return gx, gy


def classify_material(name: str, rgba: bytes | bytearray) -> str:
    lower = name.lower()
    for mat_class, keywords in FILENAME_HINTS:
        if any(kw in lower for kw in keywords):
            return mat_class

    count = max(1, len(rgba) // 4)
    sat_sum = 0.0
    luma_sum = 0.0
    opaque = 0
    green_dom = 0
    blue_dom = 0
    for i in range(0, len(rgba), 4):
        if rgba[i + 3] < 32:
            continue
        opaque += 1
        r = rgba[i] / 255.0
        g = rgba[i + 1] / 255.0
        b = rgba[i + 2] / 255.0
        mx = max(r, g, b)
        mn = min(r, g, b)
        sat_sum += 0.0 if mx == 0.0 else (mx - mn) / mx
        luma_sum += 0.2126 * r + 0.7152 * g + 0.0722 * b
        if g > r * 1.15 and g > b * 1.15:
            green_dom += 1
        if b > r * 1.15 and b > g * 1.05:
            blue_dom += 1

    denom = max(1, opaque or count)
    mean_sat = sat_sum / denom
    mean_luma = luma_sum / denom
    if blue_dom / denom > 0.55 and mean_sat > 0.25:
        return "water"
    if green_dom / denom > 0.55 and mean_sat > 0.22:
        return "foliage"
    if mean_sat < 0.12 and mean_luma > 0.48:
        return "metal"
    if mean_sat < 0.18 and mean_luma <= 0.48:
        return "stone"
    return "default"


def srgb_to_linear(channel: float) -> float:
    return channel / 12.92 if channel <= 0.04045 else ((channel + 0.055) / 1.055) ** 2.4


def generate_pbr_maps(
    width: int,
    height: int,
    rgba: bytes | bytearray,
    *,
    material_class: str = "default",
    params: PbrParams = PbrParams(),
) -> tuple[bytearray, bytearray, bytearray]:
    """Generate tangent-space OpenGL normal (_n), ORM (_orm), and emissive (_e) RGB buffers."""
    ao_base, rough_base, metal_base, prof_normal, emissive_gain = MATERIAL_PROFILES.get(
        material_class, MATERIAL_PROFILES["default"]
    )
    strength = prof_normal if params.normal_strength is None else params.normal_strength
    luma_threshold = params.luma_threshold
    chroma_threshold = params.chroma_threshold
    for label, value in (
        ("luma_threshold", luma_threshold),
        ("chroma_threshold", chroma_threshold),
    ):
        if not 0 <= value <= 1:
            raise ValueError(f"{label} must be in [0, 1]")
    if not math.isfinite(strength) or strength < 0:
        raise ValueError("normal_strength must be finite and nonnegative")
    total = width * height
    if width <= 0 or height <= 0 or len(rgba) != total * 4:
        raise ValueError("Invalid RGBA dimensions")
    if material_class == "ui":
        return (
            bytearray((128, 128, 255)) * total,
            bytearray((255, 255, 0)) * total,
            bytearray(total * 3),
        )
    luma = luma_grid(width, height, rgba)
    # Hidden color must not affect gradients along a cutout.
    for i, alpha in enumerate(rgba[3::4]):
        if not alpha:
            luma[i] = 0.0
    normal_rgb = bytearray(total * 3)
    orm_rgb = bytearray(total * 3)
    emissive_rgb = bytearray(total * 3)

    for y in range(height):
        for x in range(width):
            idx = y * width + x
            out = idx * 3
            p = idx * 4

            if not rgba[p + 3]:
                normal_rgb[out : out + 3] = (128, 128, 255)
                orm_rgb[out : out + 3] = (255, 255, 0)
                continue

            gx1, gy1 = _scharr_grad(luma, width, height, x, y, 1)
            gx2, gy2 = _scharr_grad(luma, width, height, x, y, 2)
            dx = 0.65 * gx1 + 0.35 * gx2
            dy = 0.65 * gy1 + 0.35 * gy2

            # Tangent-space OpenGL (+Y up): flip screen-space +Y derivative.
            nx = -dx * strength
            ny = dy * strength
            nz = 1.0
            inv_len = 1.0 / math.hypot(nx, ny, nz)
            normal_rgb[out] = clamp_byte((nx * inv_len * 0.5 + 0.5) * 255.0)
            normal_rgb[out + 1] = clamp_byte((ny * inv_len * 0.5 + 0.5) * 255.0)
            normal_rgb[out + 2] = clamp_byte((nz * inv_len * 0.5 + 0.5) * 255.0)

            local_avg = (
                _sample_clamped(luma, width, height, x - 1, y)
                + _sample_clamped(luma, width, height, x + 1, y)
                + _sample_clamped(luma, width, height, x, y - 1)
                + _sample_clamped(luma, width, height, x, y + 1)
            ) * 0.25
            cavity = max(0.0, local_avg - luma[idx])
            grad_mag = math.sqrt(dx * dx + dy * dy)
            ao = clamp01(ao_base - cavity * 1.8)
            rough = clamp01(rough_base + grad_mag * 0.25)
            metal = clamp01(metal_base)
            orm_rgb[out] = clamp_byte(ao * 255.0)
            orm_rgb[out + 1] = clamp_byte(rough * 255.0)
            orm_rgb[out + 2] = clamp_byte(metal * 255.0)

            alpha = rgba[p + 3]
            if alpha >= 64 and emissive_gain > 0.0:
                r = rgba[p] / 255.0
                g = rgba[p + 1] / 255.0
                b = rgba[p + 2] / 255.0
                mx = max(r, g, b)
                mn = min(r, g, b)
                sat = 0.0 if mx == 0.0 else (mx - mn) / mx
                lum = luma[idx]
                if lum >= luma_threshold and sat >= chroma_threshold:
                    lum_t = clamp01(
                        (lum - luma_threshold) / max(1e-5, 1.0 - luma_threshold)
                    )
                    sat_t = clamp01(
                        (sat - chroma_threshold) / max(1e-5, 1.0 - chroma_threshold)
                    )
                    gate = clamp01(
                        (0.35 + 0.65 * lum_t) * (0.35 + 0.65 * sat_t) * emissive_gain
                    )
                    emissive_rgb[out] = clamp_byte(srgb_to_linear(r) * gate * 255.0)
                    emissive_rgb[out + 1] = clamp_byte(srgb_to_linear(g) * gate * 255.0)
                    emissive_rgb[out + 2] = clamp_byte(srgb_to_linear(b) * gate * 255.0)
    return normal_rgb, orm_rgb, emissive_rgb


def toml_str(value: str) -> str:
    return json.dumps(value, ensure_ascii=False)


def format_pack_header_toml(
    pack_id: str,
    name: str,
    version: str,
    category: str,
    extra: tuple[str, ...],
) -> list[str]:
    return [
        "schema = 1",
        f"id = {toml_str(pack_id)}",
        f"name = {toml_str(name)}",
        f"version = {toml_str(version)}",
        f"category = {toml_str(category)}",
        *extra,
    ]


def add_pack_cli_args(
    parser: argparse.ArgumentParser,
    *,
    output_help: str,
    default_id: str,
    default_name: str,
    pack_help: str,
    pack_flags: tuple[str, ...] = ("--pack",),
) -> None:
    parser.add_argument("input_dir", type=Path, help="Directory of source PNG textures")
    parser.add_argument("output_dir", type=Path, help=output_help)
    parser.add_argument("--id", dest="pack_id", default=default_id, help="Pack ID")
    parser.add_argument("--name", default=default_name, help="Display name")
    parser.add_argument("--version", default="1.0.0", help="Pack version")
    parser.add_argument(*pack_flags, dest="pack_out", type=Path, help=pack_help)
    parser.add_argument(
        "--pure-python",
        action="store_true",
        help="Force pure-Python PNG codec fallback",
    )


def _format_pack_toml(
    options: ModernizeOptions,
    source_count: int,
    results: list[AssetResult],
) -> str:
    lines = format_pack_header_toml(
        options.pack_id,
        options.name,
        options.version,
        "textures",
        (
            "textures = true",
            f"source_files = {source_count}",
            f"unique_assets = {len(results)}",
            f"deduplicated_duplicates = {source_count - len(results)}",
            "",
        ),
    )
    for item in results:
        sources_toml = ", ".join(toml_str(s) for s in item.sources)
        lines.extend(
            [
                "[[assets]]",
                f"key = {toml_str(item.key)}",
                f"sha256 = {toml_str(item.sha256)}",
                f"width = {item.width}",
                f"height = {item.height}",
                f"material = {toml_str(item.material_class)}",
                f"asset_class = {toml_str(item.asset_class)}",
                *(
                    [f"coverage = {toml_str(item.coverage_path)}"]
                    if item.coverage_path
                    else []
                ),
                f"render = {toml_str(item.render_path)}",
                f"normal = {toml_str(item.normal_path)}",
                f"orm = {toml_str(item.orm_path)}",
                f"emissive = {toml_str(item.emissive_path)}",
                f"sources = [{sources_toml}]",
                "",
            ]
        )
    return "\n".join(lines)


def _format_materials_toml(results: list[AssetResult]) -> str:
    lines = [
        "schema = 1",
        'albedo_color_space = "srgb"',
        'normal_space = "tangent"',
        'normal_convention = "OpenGL +Y"',
        'normal_color_space = "linear"',
        'orm_color_space = "linear"',
        'orm_channels = ["occlusion", "roughness", "metallic"]',
        'emissive_color_space = "linear"',
        "",
    ]
    for item in results:
        surface = SURFACES[item.asset_class]
        _, rough_base, metal_base, _, _ = MATERIAL_PROFILES[item.material_class]
        lines.extend(
            [
                "[[materials]]",
                f"key = {toml_str(item.key)}",
                f"class = {toml_str(item.material_class)}",
                f"asset_class = {toml_str(item.asset_class)}",
                f"albedo = {toml_str(item.render_path)}",
                f"emissive_channels = {toml_str('red' if RENDER_KEY.fullmatch(item.key) else 'rgb')}",
                "uv_set = 0",
                f"tangent_basis = {toml_str(surface.tangent_basis)}",
                f"lighting = {toml_str(surface.lighting)}",
                f"shadow_caster = {str(surface.shadow_caster).lower()}",
                f"normal = {toml_str(item.normal_path)}",
                f"orm = {toml_str(item.orm_path)}",
                f"emissive = {toml_str(item.emissive_path)}",
                f"roughness = {rough_base:.2f}",
                f"metallic = {metal_base:.2f}",
                f"normal_strength = {item.normal_strength}",
                f"emissive_gain = {item.emissive_gain:.2f}",
                "",
            ]
        )
    return "\n".join(lines)


def _write_outputs(
    output_dir: Path, pack_entries: dict[str, bytes], *, check: bool
) -> None:
    if check:
        stale = {
            p.relative_to(output_dir).as_posix()
            for p in (output_dir / "media").rglob("*.png")
        } - pack_entries.keys()
        if stale:
            raise ValueError(f"Unexpected companion output: {min(stale)}")
    for path, data in pack_entries.items():
        dest = output_dir / path
        if check:
            if not dest.is_file() or dest.read_bytes() != data:
                raise ValueError(f"Missing or changed output: {path}")
            continue
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(data)


def _modernize_asset(
    png_path: Path,
    input_dir: Path,
    config,
    options: ModernizeOptions,
    assets: dict[str, AssetResult],
    pack_entries: dict[str, bytes],
) -> None:
    from tools.generate_brightmaps import generate_brightmap, material_for

    rel = png_path.relative_to(input_dir)
    width, height, rgba = load_rgba(png_path, pure_python=options.pure_python)
    digest = rgba_sha256(width, height, rgba)
    bound = render_key(rel, width, height, albedo=True)
    role, mat_class, gene = material_for(rel, rgba, config, options.asset_class)
    gain = gene.gain if gene else MATERIAL_PROFILES[mat_class][4]

    # Identical artwork can have different bindings or material semantics.
    key = bound or digest[:16]
    variant = role, mat_class, gain
    if not bound and key in assets and assets[key].variant != variant:
        key = hashlib.sha256(
            f"{digest}:{role}:{mat_class}:{gain}".encode()
        ).hexdigest()[:16]
    if key in assets:
        previous = assets[key]
        if previous.sha256 != digest or previous.variant != variant:
            raise ValueError(f"Conflicting bindings for {key}")
        assets[key] = replace(previous, sources=(*previous.sources, rel.as_posix()))
        return

    strength = (
        MATERIAL_PROFILES[mat_class][3]
        if options.pbr.normal_strength is None or role == "ui"
        else options.pbr.normal_strength
    )
    normal, orm, emission = generate_pbr_maps(
        width,
        height,
        rgba,
        material_class=mat_class,
        params=replace(options.pbr, normal_strength=strength),
    )
    if gene:
        emission = generate_brightmap(
            width, height, rgba, rel_path=rel.as_posix(), config=config
        )[0]
    if bound:
        emission = emission_mask(emission)
    render_path = f"media/render/{key}.png"
    normal_path, orm_path, emissive_path = companion_paths(key)
    pack_entries[render_path] = encode_png(width, height, rgba, rgba=True)
    for path, pixels in (
        (normal_path, normal),
        (orm_path, orm),
        (emissive_path, emission),
    ):
        pack_entries[path] = encode_png(width, height, pixels, rgba=False)
    coverage_path = None
    if role == "sprites":
        coverage_path = f"media/coverage/{key}.png"
        pack_entries[coverage_path] = _encode_png(width, height, rgba[3::4], 1)

    assets[key] = AssetResult(
        key=key,
        sha256=digest,
        width=width,
        height=height,
        material_class=mat_class,
        sources=(rel.as_posix(),),
        render_path=render_path,
        normal_path=normal_path,
        orm_path=orm_path,
        emissive_path=emissive_path,
        asset_class=role,
        normal_strength=strength,
        coverage_path=coverage_path,
        emissive_gain=gain,
    )


def _write_modernize_pack(
    options: ModernizeOptions, pack_entries: dict[str, bytes]
) -> None:
    pack_out = options.pack_out
    if pack_out is None:
        return
    manifest = (
        "schema = 1\n"
        f"id = {toml_str(options.pack_id)}\n"
        f"name = {toml_str(options.name)}\n"
        f"version = {toml_str(options.version)}\n"
        'category = "textures"\n'
        'description = "Companion PBR textures with normals, ORM, and emissive brightmaps."\n'
        "textures = true\n"
    ).encode()
    pack_entries["mod.toml"] = manifest
    if len(pack_entries) > 1000 or sum(map(len, pack_entries.values())) > 64 << 20:
        raise ValueError("Split texture pack to fit 1000 entries and 64 MiB")
    if options.check:
        with zipfile.ZipFile(pack_out) as archive:
            if sorted(archive.namelist()) != sorted(pack_entries):
                raise ValueError("Archive entries differ")
            for path, data in pack_entries.items():
                if archive.read(path) != data:
                    raise ValueError(f"Changed archive member: {path}")
        return
    pack_out.parent.mkdir(parents=True, exist_ok=True)
    write_pack(pack_out, pack_entries)


def modernize_directory(
    input_dir: Path,
    output_dir: Path,
    options: ModernizeOptions = ModernizeOptions(),
) -> list[AssetResult]:
    strength = options.pbr.normal_strength
    if strength is not None and (not math.isfinite(strength) or strength < 0):
        raise ValueError("normal_strength must be finite and nonnegative")
    if options.asset_class is not None and options.asset_class not in SURFACES:
        raise ValueError(f"Unknown asset class: {options.asset_class}")

    from tools.generate_brightmaps import load_brightmap_config

    config = load_brightmap_config()
    assets: dict[str, AssetResult] = {}
    pack_entries: dict[str, bytes] = {}
    for png_path in albedo_sources(input_dir, output_dir):
        _modernize_asset(png_path, input_dir, config, options, assets, pack_entries)
    if not assets:
        raise ValueError("No albedo PNGs found")
    results = [assets[key] for key in sorted(assets)]
    pack_entries["pack.toml"] = _format_pack_toml(
        options, sum(len(item.sources) for item in results), results
    ).encode("utf-8")
    pack_entries["materials.toml"] = _format_materials_toml(results).encode("utf-8")
    if options.pack_out and options.pack_out.suffix.lower() not in (".zip", ".pk4"):
        raise ValueError("Expected a .zip or .pk4 archive")
    _write_outputs(output_dir, pack_entries, check=options.check)
    _write_modernize_pack(options, pack_entries)
    return results


def _terrain_aliases(draws: Path) -> dict[str, set[str]]:
    """Only captured draw records establish the decoded to raw VRAM relationship."""
    aliases = defaultdict(set)
    if not draws.is_dir():
        raise ValueError(f"Missing draw metadata directory: {draws}")
    for path in draws.rglob("*.json"):
        match = RENDER_KEY.fullmatch(path.stem)
        if not match or path.stem.startswith("tex-"):
            continue
        row = json.loads(path.read_bytes())
        raw = row.get("raw_id") if isinstance(row, dict) else None
        if not isinstance(raw, str) or row.get("id") != path.stem:
            raise ValueError(f"Invalid draw alias: {path}")
        binding = RENDER_KEY.fullmatch(raw)
        if raw and (
            not raw.startswith("tex-")
            or not binding
            or binding.groups() != match.groups()
        ):
            raise ValueError(f"Invalid draw alias: {path}")
        aliases[path.stem].add(raw)
    return aliases


def _terrain_pair(job: tuple[str, bytes]) -> dict[str, bytes]:
    key, blob = job
    path = Path(key + ".png")
    width, height, rgba = load_rgba(BytesIO(blob))
    render_key(path, width, height, albedo=True)

    # Match the native texel center used by Enhanced when reducing a 4x mask.
    native = bytearray(width * height // 4)
    for channel in range(4):
        native[channel::4] = b"".join(
            rgba[(y * width + 2) * 4 + channel : (y + 1) * width * 4 : 16]
            for y in range(2, height, 4)
        )
    w, h = width // 4, height // 4
    normal, orm, _ = generate_pbr_maps(
        w, h, native, material_class=classify_material("", native)
    )
    n_path, orm_path, _ = companion_paths(key)
    return {
        n_path: encode_png_pure(w, h, normal, rgba=False),
        orm_path: encode_png_pure(w, h, orm, rgba=False),
    }


def _index_terrain(archive, layers):

    for name in archive.namelist():
        parts = name.split("/")
        if len(parts) != 3 or parts[0] != "media" or parts[1] not in layers:
            continue
        layer, filename = parts[1:]
        key = filename.removesuffix(".png")
        if (
            not filename.endswith(".png")
            or not RENDER_KEY.fullmatch(key)
            or key in layers[layer]
        ):
            raise ValueError(f"Invalid or duplicate terrain binding: {name}")
        size = png_size(archive.read(name), name)
        render_key(Path(filename), *size, albedo=layer == "render")
        layers[layer][key] = archive if layer == "render" else size


def _write_terrain_pairs(output, renders, pending, pool):
    batch = {}
    size = 0
    count = 0

    def flush():
        nonlocal count
        count += 1
        stem = f"terrain-companions-{count:03}"
        write_texture_set(
            output / f"{stem}.zip",
            stem,
            f"Terrain companions {count}",
            "BOF3",
            batch,
        )

    for start in range(0, len(pending), 256):
        work = (
            (key, renders[key].read(f"media/render/{key}.png"))
            for key in pending[start : start + 256]
        )
        results = (
            pool.map(_terrain_pair, work, chunksize=8)
            if pool
            else map(_terrain_pair, work)
        )
        for pair in results:
            added = sum(map(len, pair.values()))
            if batch and (len(batch) + len(pair) >= 1000 or size + added > 63 << 20):
                flush()
                batch.clear()
                size = 0
            batch.update(pair)
            size += added
    if batch:
        flush()
    return count


def complete_terrain(
    banks: list[Path], output: Path, *, draws: Path | None = None, jobs: int = 1
) -> dict[str, int]:
    """Write companion-only banks for terrain with neither a direct nor a proven raw pair."""
    layers = {"render": {}, "normals": {}, "orm": {}}
    aliases = _terrain_aliases(draws) if draws else {}
    if output.exists() and any(output.iterdir()):
        raise ValueError("Choose an empty directory for terrain supplements")
    if jobs < 1:
        raise ValueError("Expected positive job count")
    with ExitStack() as stack:
        for path in sorted(banks):
            _index_terrain(stack.enter_context(zipfile.ZipFile(path)), layers)
        renders = layers["render"]
        pairs = layers["normals"].keys()
        if not renders or layers["normals"] != layers["orm"]:
            raise ValueError("Expected terrain renders and paired normal/ORM keys")
        missing = renders.keys() - pairs
        covered = {key for key in missing if aliases.get(key) and aliases[key] <= pairs}
        pending = sorted(missing - covered)
        output.mkdir(parents=True, exist_ok=True)
        pool = stack.enter_context(ProcessPoolExecutor(jobs)) if jobs > 1 else None
        count = _write_terrain_pairs(output, renders, pending, pool)
    return {
        "renders": len(renders),
        "direct": len(renders) - len(missing),
        "aliased": len(covered),
        "generated": len(pending),
        "archives": count,
    }


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    add_pack_cli_args(
        parser,
        output_help="Output directory for PBR maps and TOML",
        default_id="modern-pbr",
        default_name="Modern PBR Pack",
        pack_flags=("--pack", "--pk4"),
        pack_help="Optional ZIP (or legacy PK4) archive",
    )
    parser.add_argument(
        "--terrain-banks",
        metavar="GLOB",
        help="Complete missing normal/ORM pairs across matching terrain ZIPs",
    )
    parser.add_argument(
        "--draws", type=Path, help="Enhanced draw JSON tree for terrain aliases"
    )
    parser.add_argument("--jobs", type=int, default=1, help="Terrain bake processes")
    parser.add_argument(
        "--asset-class", choices=SURFACES, help="Override folder-based classification"
    )
    parser.add_argument(
        "--check",
        action="store_true",
        help="Compare existing outputs against a fresh generation without writing",
    )
    parser.add_argument(
        "--normal-strength", type=float, help="Override per-material normal strength"
    )
    parser.add_argument("--luma-threshold", type=float, default=0.62)
    parser.add_argument("--chroma-threshold", type=float, default=0.38)
    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    try:
        if args.terrain_banks:
            if (
                args.check
                or args.pure_python
                or args.pack_out
                or args.asset_class
                or args.normal_strength is not None
            ):
                parser.error(
                    "Terrain supplements use their own archive and material settings"
                )
            report = complete_terrain(
                list(args.input_dir.glob(args.terrain_banks)),
                args.output_dir,
                draws=args.draws,
                jobs=args.jobs,
            )
            print(json.dumps(report, sort_keys=True))
            return 0
        if args.draws or args.jobs != 1:
            parser.error("--draws and --jobs require --terrain-banks")
        options = ModernizeOptions(
            pack_id=args.pack_id,
            name=args.name,
            version=args.version,
            pack_out=args.pack_out,
            pbr=PbrParams(
                normal_strength=args.normal_strength,
                luma_threshold=args.luma_threshold,
                chroma_threshold=args.chroma_threshold,
            ),
            pure_python=args.pure_python,
            asset_class=args.asset_class,
            check=args.check,
        )
        results = modernize_directory(args.input_dir, args.output_dir, options)
    except (ValueError, OSError, zipfile.BadZipFile) as exc:
        parser.error(str(exc))
    counts = Counter(item.asset_class for item in results)
    action = "Verified" if args.check else "Generated"
    print(f"{action} {len(results)} unique PBR asset sets in {args.output_dir}")
    print(" ".join(f"{role}={counts[role]}" for role in SURFACES))
    if args.pack_out and not args.check:
        print(f"Wrote deterministic pack {args.pack_out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
