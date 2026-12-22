#!/usr/bin/env python3
"""Deterministic legacy-to-modern companion PBR generator for Breath of Fire III packs.

Generates:
  - multi-scale Scharr tangent-space OpenGL (+Y) normal maps (`media/normals/<key>_n.png`)
  - material-classified linear ORM maps (`media/orm/<key>_orm.png`, R=AO, G=Rough, B=Metal)
  - chroma/spectral-gated linear emissive brightmaps (`media/emissive/<key>_e.png`)
  - SHA-256 deduplicated `pack.toml` and `materials.toml` (`schema = 1`)
  - optional deterministic `.pk4` archive via `pack_writer.write_pack`

Uses Pillow/numpy automatically when installed, with a pure-Python zlib/struct PNG fallback
supporting 8-bit Grayscale, Grayscale+Alpha, RGB, RGBA, and Indexed (PLTE/tRNS) PNGs.
"""

from __future__ import annotations

import argparse
import hashlib
import math
import re
import struct
import sys
import zlib
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from pack_writer import write_pack

PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"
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
    "crystal": (0.96, 0.14, 0.25, 1.8, 1.15),
    "emissive": (1.00, 0.35, 0.00, 1.0, 1.40),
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


_clamp_byte = clamp_byte
_clamp01 = clamp01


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
    data = path.read_bytes()
    if len(data) < 8 or data[:8] != PNG_SIGNATURE:
        raise ValueError(f"Not a valid PNG file: {path}")

    pos = 8
    width = 0
    height = 0
    bit_depth = 0
    color_type = -1
    interlace = 0
    plte = b""
    trns = b""
    idat_parts: list[bytes] = []

    while pos + 8 <= len(data):
        length = struct.unpack(">I", data[pos : pos + 4])[0]
        chunk_type = data[pos + 4 : pos + 8]
        chunk_start = pos + 8
        chunk_end = chunk_start + length
        if chunk_end + 4 > len(data):
            raise ValueError(f"Truncated PNG chunk {chunk_type!r} in {path}")
        payload = data[chunk_start:chunk_end]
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

    if width <= 0 or height <= 0:
        raise ValueError(f"Invalid PNG dimensions in {path}")
    if interlace != 0:
        raise ValueError(
            f"Interlaced PNG is unsupported by pure-Python decoder: {path}"
        )
    if bit_depth != 8:
        raise ValueError(f"Only 8-bit PNG is supported by pure-Python decoder: {path}")

    channels_map = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}
    if color_type not in channels_map:
        raise ValueError(f"Unsupported PNG color type {color_type} in {path}")
    bpp = channels_map[color_type]
    stride = width * bpp
    raw = zlib.decompress(b"".join(idat_parts))
    expected = height * (1 + stride)
    if len(raw) != expected:
        raise ValueError(f"Unexpected decompressed PNG size in {path}")

    rows: list[bytearray] = []
    offset = 0
    prev = bytearray(stride)
    for _ in range(height):
        filt = raw[offset]
        offset += 1
        row = bytearray(raw[offset : offset + stride])
        offset += stride
        if filt == 1:  # Sub
            for i in range(bpp, stride):
                row[i] = (row[i] + row[i - bpp]) & 0xFF
        elif filt == 2:  # Up
            for i in range(stride):
                row[i] = (row[i] + prev[i]) & 0xFF
        elif filt == 3:  # Average
            for i in range(stride):
                left = row[i - bpp] if i >= bpp else 0
                row[i] = (row[i] + ((left + prev[i]) >> 1)) & 0xFF
        elif filt == 4:  # Paeth
            for i in range(stride):
                left = row[i - bpp] if i >= bpp else 0
                up_left = prev[i - bpp] if i >= bpp else 0
                row[i] = (row[i] + _paeth(left, prev[i], up_left)) & 0xFF
        elif filt != 0:
            raise ValueError(f"Unsupported PNG row filter {filt} in {path}")
        rows.append(row)
        prev = row

    rgba = bytearray(width * height * 4)
    dst = 0
    for row in rows:
        if color_type == 6:  # RGBA
            rgba[dst : dst + width * 4] = row
            dst += width * 4
        elif color_type == 2:  # RGB
            for x in range(width):
                si = x * 3
                rgba[dst] = row[si]
                rgba[dst + 1] = row[si + 1]
                rgba[dst + 2] = row[si + 2]
                rgba[dst + 3] = 255
                dst += 4
        elif color_type == 0:  # Grayscale
            for x in range(width):
                g = row[x]
                rgba[dst] = g
                rgba[dst + 1] = g
                rgba[dst + 2] = g
                rgba[dst + 3] = 255
                dst += 4
        elif color_type == 4:  # Grayscale + Alpha
            for x in range(width):
                g = row[x * 2]
                a = row[x * 2 + 1]
                rgba[dst] = g
                rgba[dst + 1] = g
                rgba[dst + 2] = g
                rgba[dst + 3] = a
                dst += 4
        else:  # Indexed (color_type == 3)
            for x in range(width):
                idx = row[x]
                pi = idx * 3
                rgba[dst] = plte[pi] if pi + 2 < len(plte) else 0
                rgba[dst + 1] = plte[pi + 1] if pi + 2 < len(plte) else 0
                rgba[dst + 2] = plte[pi + 2] if pi + 2 < len(plte) else 0
                rgba[dst + 3] = trns[idx] if idx < len(trns) else 255
                dst += 4
    return width, height, rgba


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
    channels = 4 if rgba else 3
    color_type = 6 if rgba else 2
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


def load_rgba(path: Path, *, pure_python: bool = False) -> tuple[int, int, bytearray]:
    if not pure_python and HAS_FAST_IMAGING:
        with _PILImage.open(path) as img:
            converted = img.convert("RGBA")
            width, height = converted.size
            return width, height, bytearray(converted.tobytes())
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


_luma_grid = luma_grid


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


def generate_pbr_maps(
    width: int,
    height: int,
    rgba: bytes | bytearray,
    *,
    material_class: str = "default",
    normal_strength: float | None = None,
    luma_threshold: float = 0.62,
    chroma_threshold: float = 0.38,
) -> tuple[bytearray, bytearray, bytearray]:
    """Generate tangent-space OpenGL normal (_n), ORM (_orm), and emissive (_e) RGB buffers."""
    ao_base, rough_base, metal_base, prof_normal, emissive_gain = MATERIAL_PROFILES.get(
        material_class, MATERIAL_PROFILES["default"]
    )
    strength = prof_normal if normal_strength is None else normal_strength
    luma = _luma_grid(width, height, rgba)
    total = width * height
    normal_rgb = bytearray(total * 3)
    orm_rgb = bytearray(total * 3)
    emissive_rgb = bytearray(total * 3)

    for y in range(height):
        for x in range(width):
            idx = y * width + x
            out = idx * 3
            p = idx * 4

            gx1, gy1 = _scharr_grad(luma, width, height, x, y, 1)
            gx2, gy2 = _scharr_grad(luma, width, height, x, y, 2)
            dx = 0.65 * gx1 + 0.35 * gx2
            dy = 0.65 * gy1 + 0.35 * gy2

            # Tangent-space OpenGL (+Y up): flip screen-space +Y derivative.
            nx = -dx * strength
            ny = dy * strength
            nz = 1.0
            inv_len = 1.0 / math.sqrt(nx * nx + ny * ny + nz * nz)
            normal_rgb[out] = _clamp_byte((nx * inv_len * 0.5 + 0.5) * 255.0)
            normal_rgb[out + 1] = _clamp_byte((ny * inv_len * 0.5 + 0.5) * 255.0)
            normal_rgb[out + 2] = _clamp_byte((nz * inv_len * 0.5 + 0.5) * 255.0)

            local_avg = (
                _sample_clamped(luma, width, height, x - 1, y)
                + _sample_clamped(luma, width, height, x + 1, y)
                + _sample_clamped(luma, width, height, x, y - 1)
                + _sample_clamped(luma, width, height, x, y + 1)
            ) * 0.25
            cavity = max(0.0, local_avg - luma[idx])
            grad_mag = math.sqrt(dx * dx + dy * dy)
            ao = _clamp01(ao_base - cavity * 1.8)
            rough = _clamp01(rough_base + grad_mag * 0.25)
            metal = _clamp01(metal_base)
            orm_rgb[out] = _clamp_byte(ao * 255.0)
            orm_rgb[out + 1] = _clamp_byte(rough * 255.0)
            orm_rgb[out + 2] = _clamp_byte(metal * 255.0)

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
                    lum_t = _clamp01(
                        (lum - luma_threshold) / max(1e-5, 1.0 - luma_threshold)
                    )
                    sat_t = _clamp01(
                        (sat - chroma_threshold) / max(1e-5, 1.0 - chroma_threshold)
                    )
                    gate = _clamp01(
                        (0.35 + 0.65 * lum_t) * (0.35 + 0.65 * sat_t) * emissive_gain
                    )
                    emissive_rgb[out] = _clamp_byte(r * gate * 255.0)
                    emissive_rgb[out + 1] = _clamp_byte(g * gate * 255.0)
                    emissive_rgb[out + 2] = _clamp_byte(b * gate * 255.0)
    return normal_rgb, orm_rgb, emissive_rgb


def toml_str(value: str) -> str:
    escaped = value.replace("\\", "\\\\").replace('"', '\\"')
    return f'"{escaped}"'


_toml_str = toml_str


def _format_pack_toml(
    *,
    pack_id: str,
    name: str,
    version: str,
    source_count: int,
    results: list[AssetResult],
) -> str:
    lines = [
        "schema = 1",
        f"id = {_toml_str(pack_id)}",
        f"name = {_toml_str(name)}",
        f"version = {_toml_str(version)}",
        'category = "textures"',
        "textures = true",
        f"source_files = {source_count}",
        f"unique_assets = {len(results)}",
        f"deduplicated_duplicates = {source_count - len(results)}",
        "",
    ]
    for item in results:
        sources_toml = ", ".join(_toml_str(s) for s in item.sources)
        lines.extend(
            [
                "[[assets]]",
                f"key = {_toml_str(item.key)}",
                f"sha256 = {_toml_str(item.sha256)}",
                f"width = {item.width}",
                f"height = {item.height}",
                f"material = {_toml_str(item.material_class)}",
                f"render = {_toml_str(item.render_path)}",
                f"normal = {_toml_str(item.normal_path)}",
                f"orm = {_toml_str(item.orm_path)}",
                f"emissive = {_toml_str(item.emissive_path)}",
                f"sources = [{sources_toml}]",
                "",
            ]
        )
    return "\n".join(lines)


def _format_materials_toml(results: list[AssetResult]) -> str:
    lines = ["schema = 1", ""]
    for item in results:
        _, rough_base, metal_base, norm_strength, emissive_gain = MATERIAL_PROFILES.get(
            item.material_class, MATERIAL_PROFILES["default"]
        )
        lines.extend(
            [
                "[[materials]]",
                f"key = {_toml_str(item.key)}",
                f"class = {_toml_str(item.material_class)}",
                f"normal = {_toml_str(item.normal_path)}",
                f"orm = {_toml_str(item.orm_path)}",
                f"emissive = {_toml_str(item.emissive_path)}",
                f"roughness = {rough_base:.2f}",
                f"metallic = {metal_base:.2f}",
                f"normal_strength = {norm_strength:.2f}",
                f"emissive_gain = {emissive_gain:.2f}",
                "",
            ]
        )
    return "\n".join(lines)


def modernize_directory(
    input_dir: Path,
    output_dir: Path,
    *,
    pack_id: str = "modern-pbr",
    name: str = "Modern PBR Pack",
    version: str = "1.0.0",
    pk4_out: Path | None = None,
    normal_strength: float | None = None,
    luma_threshold: float = 0.62,
    chroma_threshold: float = 0.38,
    pure_python: bool = False,
) -> list[AssetResult]:
    if not input_dir.is_dir():
        raise FileNotFoundError(f"Input directory not found: {input_dir}")

    all_files = sorted(p for p in input_dir.rglob("*") if p.is_file())
    for file_path in all_files:
        rel = file_path.relative_to(input_dir).as_posix()
        if FORBIDDEN_MOVIE_RE.search(rel):
            raise ValueError(f"Forbidden movie asset in input directory: {rel}")

    png_files = [p for p in all_files if p.suffix.lower() == ".png"]
    by_digest: dict[str, tuple[int, int, bytearray, str, list[str]]] = {}
    for png_path in png_files:
        rel = png_path.relative_to(input_dir).as_posix()
        width, height, rgba = load_rgba(png_path, pure_python=pure_python)
        digest = rgba_sha256(width, height, rgba)
        if digest not in by_digest:
            mat_class = classify_material(rel, rgba)
            by_digest[digest] = (width, height, rgba, mat_class, [rel])
        else:
            by_digest[digest][4].append(rel)

    results: list[AssetResult] = []
    pack_entries: dict[str, bytes] = {}
    output_dir.mkdir(parents=True, exist_ok=True)

    for digest in sorted(by_digest):
        width, height, rgba, mat_class, sources = by_digest[digest]
        key = digest[:16]
        render_rel = f"media/render/{key}.png"
        normal_rel = f"media/normals/{key}_n.png"
        orm_rel = f"media/orm/{key}_orm.png"
        emissive_rel = f"media/emissive/{key}_e.png"

        normal_rgb, orm_rgb, emissive_rgb = generate_pbr_maps(
            width,
            height,
            rgba,
            material_class=mat_class,
            normal_strength=normal_strength,
            luma_threshold=luma_threshold,
            chroma_threshold=chroma_threshold,
        )
        files = {
            render_rel: encode_png(
                width, height, rgba, rgba=True, pure_python=pure_python
            ),
            normal_rel: encode_png(
                width, height, normal_rgb, rgba=False, pure_python=pure_python
            ),
            orm_rel: encode_png(
                width, height, orm_rgb, rgba=False, pure_python=pure_python
            ),
            emissive_rel: encode_png(
                width, height, emissive_rgb, rgba=False, pure_python=pure_python
            ),
        }
        for rel_path, blob in files.items():
            dest = output_dir / rel_path
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(blob)
            pack_entries[rel_path] = blob

        results.append(
            AssetResult(
                key=key,
                sha256=digest,
                width=width,
                height=height,
                material_class=mat_class,
                sources=tuple(sorted(sources)),
                render_path=render_rel,
                normal_path=normal_rel,
                orm_path=orm_rel,
                emissive_path=emissive_rel,
            )
        )

    pack_toml = _format_pack_toml(
        pack_id=pack_id,
        name=name,
        version=version,
        source_count=len(png_files),
        results=results,
    ).encode("utf-8")
    materials_toml = _format_materials_toml(results).encode("utf-8")
    (output_dir / "pack.toml").write_bytes(pack_toml)
    (output_dir / "materials.toml").write_bytes(materials_toml)
    pack_entries["pack.toml"] = pack_toml
    pack_entries["materials.toml"] = materials_toml

    if pk4_out is not None:
        manifest = (
            "schema = 1\n"
            f"id = {_toml_str(pack_id)}\n"
            f"name = {_toml_str(name)}\n"
            f"version = {_toml_str(version)}\n"
            'category = "textures"\n'
            'description = "Companion PBR textures with normals, ORM, and emissive brightmaps."\n'
            "textures = true\n"
        ).encode()
        pack_entries["mod.toml"] = manifest
        pk4_out.parent.mkdir(parents=True, exist_ok=True)
        write_pack(pk4_out, pack_entries)

    return results


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("input_dir", type=Path, help="Directory of source PNG textures")
    parser.add_argument(
        "output_dir", type=Path, help="Output directory for PBR maps and TOML"
    )
    parser.add_argument("--id", dest="pack_id", default="modern-pbr", help="Pack ID")
    parser.add_argument("--name", default="Modern PBR Pack", help="Display name")
    parser.add_argument("--version", default="1.0.0", help="Pack version")
    parser.add_argument("--pk4", type=Path, help="Optional output .pk4 archive path")
    parser.add_argument(
        "--normal-strength", type=float, help="Override per-material normal strength"
    )
    parser.add_argument("--luma-threshold", type=float, default=0.62)
    parser.add_argument("--chroma-threshold", type=float, default=0.38)
    parser.add_argument(
        "--pure-python",
        action="store_true",
        help="Force pure-Python PNG codec fallback",
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    results = modernize_directory(
        args.input_dir,
        args.output_dir,
        pack_id=args.pack_id,
        name=args.name,
        version=args.version,
        pk4_out=args.pk4,
        normal_strength=args.normal_strength,
        luma_threshold=args.luma_threshold,
        chroma_threshold=args.chroma_threshold,
        pure_python=args.pure_python,
    )
    print(f"Generated {len(results)} unique PBR asset sets in {args.output_dir}")
    if args.pk4:
        print(f"Wrote deterministic pack {args.pk4}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
