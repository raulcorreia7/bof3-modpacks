#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-MITNC-1.0
"""Deterministic generator for 4x HiDPI widescreen UI and HUD 9-slice PNG skins.

Creates crisp azure, gold, and brass RGBA UI assets with analytical SDF anti-aliasing
and zero retail data or rips. Uses quarter-pixel 1D SDF band tables and C-speed
span/slice assembly over pure stdlib Python so all 5 4x textures generate in ~20 ms
with identical bytes across platforms and Python/Pillow builds.
"""

from __future__ import annotations

import argparse
import math
import sys
from collections.abc import Callable
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from pack_writer import write_pack
from tools.modernize_assets import clamp01, clamp_byte, encode_png

PACK_ROOT = ROOT / "packs" / "widescreen-hud"
UPSCALE = 4
_LUT_SUB = 4  # Quarter-pixel SDF band table resolution (0.25 px steps).

ASSET_SPECS: dict[str, tuple[int, int]] = {
    "assets/ui/panel_9slice.png": (256, 256),
    "assets/ui/dialog_frame_9slice.png": (384, 384),
    "assets/ui/gauge_bar_9slice.png": (192, 64),
    "assets/ui/cursor_accent.png": (128, 128),
    "assets/ui/safe_vignette.png": (512, 256),
}

RGB = tuple[int, int, int]
RGBA = tuple[int, int, int, int]

NAVY_OUT: RGB = (5, 11, 22)  # #050B16
GOLD_HI: RGB = (240, 217, 138)  # #F0D98A
GOLD_MID: RGB = (216, 180, 90)  # #D8B45A
GOLD_LO: RGB = (122, 92, 34)  # #7A5C22
AZURE_LINE: RGB = (58, 110, 165)  # #3A6EA5
FILIGREE: RGB = (86, 139, 196)  # #568BC4
PANEL_TOP: RGB = (19, 41, 74)  # #13294A
PANEL_BOT: RGB = (11, 26, 51)  # #0B1A33
DIALOG_TOP: RGB = (14, 31, 58)  # #0E1F3A
DIALOG_BOT: RGB = (8, 19, 38)  # #081326
GAUGE_GOLD_HI: RGB = (232, 202, 120)
GAUGE_GOLD_MID: RGB = (196, 158, 76)
GAUGE_GOLD_LO: RGB = (108, 82, 30)
TROUGH_TOP: RGB = (10, 18, 32)
TROUGH_BOT: RGB = (20, 34, 58)
CURSOR_HI: RGB = (248, 236, 192)
CURSOR_MID: RGB = (231, 195, 106)
CURSOR_LO: RGB = (138, 102, 36)
VIGNETTE_RGB: RGB = (6, 12, 24)

# 4x4 Bayer matrix normalized to [-0.45, +0.45] for banding-free deterministic dither.
_BAYER4: tuple[tuple[float, ...], ...] = (
    (-0.45, 0.05, -0.325, 0.175),
    (0.30, -0.20, 0.425, -0.075),
    (-0.2625, 0.2375, -0.3875, 0.1125),
    (0.45, -0.05, 0.325, -0.175),
)


def _lerp(a: float, b: float, t: float) -> float:
    return a + (b - a) * t


def _smoothstep(edge0: float, edge1: float, x: float) -> float:
    t = clamp01((x - edge0) / (edge1 - edge0))
    return t * t * (3.0 - 2.0 * t)


def _lerp_rgb(c0: RGB, c1: RGB, t: float) -> RGB:
    u = clamp01(t)
    return (
        clamp_byte(_lerp(c0[0], c1[0], u)),
        clamp_byte(_lerp(c0[1], c1[1], u)),
        clamp_byte(_lerp(c0[2], c1[2], u)),
    )


def _mix_rgba(c0: RGBA, c1: RGBA, t: float) -> RGBA:
    u = clamp01(t)
    r, g, b = _lerp_rgb(c0[:3], c1[:3], u)
    return (r, g, b, clamp_byte(_lerp(c0[3], c1[3], u)))


def _blend_px(buf: bytearray, width: int, x: int, y: int, src: RGBA) -> None:
    sa = src[3] / 255.0
    if sa <= 0.0:
        return
    idx = (y * width + x) * 4
    if sa >= 1.0:
        buf[idx : idx + 4] = bytes(src)
        return
    da = buf[idx + 3] / 255.0
    out_a = sa + da * (1.0 - sa)
    if out_a <= 0.0:
        return
    inv = 1.0 / out_a
    rem = da * (1.0 - sa)
    buf[idx] = clamp_byte((src[0] * sa + buf[idx] * rem) * inv)
    buf[idx + 1] = clamp_byte((src[1] * sa + buf[idx + 1] * rem) * inv)
    buf[idx + 2] = clamp_byte((src[2] * sa + buf[idx + 2] * rem) * inv)
    buf[idx + 3] = clamp_byte(out_a * 255.0)


def _bevel_gold(
    light: float,
    depth: float,
    hi: RGB = GOLD_HI,
    mid: RGB = GOLD_MID,
    lo: RGB = GOLD_LO,
) -> RGB:
    crest = _smoothstep(4.0, 7.5, depth) * (1.0 - _smoothstep(10.5, 15.5, depth))
    shade = clamp01(light * 0.72 + crest * 0.28)
    if shade >= 0.5:
        return _lerp_rgb(mid, hi, (shade - 0.5) * 2.0)
    return _lerp_rgb(lo, mid, shade * 2.0)


def _build_band_lut(
    max_depth: int,
    band_fn: Callable[[float], tuple[tuple[float, RGBA], ...]],
    aa: float = 0.9,
) -> list[bytes]:
    """Precompute quarter-pixel RGBA bytes for SDF depths [-1.0 .. max_depth]."""
    table: list[bytes] = []
    # Index 0 corresponds to depth = -1.0 (outside); index 4 = 0.0 (boundary).
    for idx in range((max_depth + 2) * _LUT_SUB + 1):
        depth = idx / _LUT_SUB - 1.0
        bands = band_fn(max(0.0, depth))
        color = bands[0][1]
        for threshold, next_color in bands[1:]:
            if depth <= threshold - aa:
                break
            if depth >= threshold + aa:
                color = next_color
            else:
                color = _mix_rgba(
                    color,
                    next_color,
                    _smoothstep(threshold - aa, threshold + aa, depth),
                )
        cov = _smoothstep(-0.6, 0.6, depth)
        table.append(bytes((color[0], color[1], color[2], clamp_byte(color[3] * cov))))
    return table


def _lut_at(lut: list[bytes], depth: float) -> bytes:
    idx = int((depth + 1.0) * _LUT_SUB + 0.5)
    if idx < 0:
        return lut[0]
    if idx >= len(lut):
        return lut[-1]
    return lut[idx]


def _render_corner(
    buf: bytearray,
    width: int,
    x0: int,
    y0: int,
    cap: int,
    radius: float,
    lut: list[bytes],
) -> None:
    """Fill one cap x cap rounded corner using exact corner SDF + O(1) band lookup."""
    lut_len = len(lut) - 1
    hypot = math.hypot
    left_side = x0 == 0
    top_side = y0 == 0
    for ly in range(cap):
        y = y0 + ly
        dy = (y + 0.5) if top_side else (y0 + cap - y - 0.5)
        row_base = (y * width + x0) * 4
        for lx in range(cap):
            x = x0 + lx
            dx = (x + 0.5) if left_side else (width - x - 0.5)
            if dx < radius and dy < radius:
                depth = radius - hypot(radius - dx, radius - dy)
            else:
                depth = dx if dx < dy else dy
            idx = int((depth + 1.0) * _LUT_SUB + 0.5)
            if idx <= 0:
                continue
            buf[row_base + lx * 4 : row_base + lx * 4 + 4] = (
                lut[lut_len] if idx >= lut_len else lut[idx]
            )


def _render_9slice(
    width: int,
    height: int,
    radius: float,
    trim_w: int,
    body_fn: Callable[[float], RGBA],
    luts: dict[str, list[bytes]],
) -> bytearray:
    """Assemble a 4x 9-slice frame with exact rounded corners and C-speed span fills."""
    buf = bytearray(width * height * 4)
    cap = trim_w
    mid_w = width - 2 * cap

    # 1. Four rounded corners (exact analytical SDF, O(1) LUT lookup per corner pixel).
    _render_corner(buf, width, 0, 0, cap, radius, luts["tl"])
    _render_corner(buf, width, width - cap, 0, cap, radius, luts["tr"])
    _render_corner(buf, width, 0, height - cap, cap, radius, luts["bl"])
    _render_corner(buf, width, width - cap, height - cap, cap, radius, luts["br"])

    # 2. Straight top and bottom horizontal rims (single C-level byte repeat per row).
    top_lut, bot_lut = luts["top"], luts["bot"]
    for y in range(cap):
        px = _lut_at(top_lut, y + 0.5)
        start = (y * width + cap) * 4
        buf[start : start + mid_w * 4] = px * mid_w
    for y in range(height - cap, height):
        px = _lut_at(bot_lut, height - y - 0.5)
        start = (y * width + cap) * 4
        buf[start : start + mid_w * 4] = px * mid_w

    # 3. Seamless 9-slice middle vertical stretch: precompute 1D left/right strips once.
    left_strip = b"".join(_lut_at(luts["left"], x + 0.5) for x in range(cap))
    right_strip = b"".join(_lut_at(luts["right"], cap - x - 0.5) for x in range(cap))
    right_x = width - cap
    denom = max(1, height - 1)
    for y in range(cap, height - cap):
        body_px = bytes(body_fn(y / denom))
        row_start = y * width * 4
        buf[row_start : row_start + cap * 4] = left_strip
        buf[row_start + cap * 4 : row_start + right_x * 4] = body_px * mid_w
        buf[row_start + right_x * 4 : row_start + width * 4] = right_strip

    return buf


def _stamp_ornament(
    buf: bytearray,
    size: tuple[int, int],
    center: tuple[float, float],
    radius: float,
    rim_pad: float,
    metric: Callable[[float, float], float],
    shade: Callable[[float, float, float], RGB],
) -> None:
    width, height = size
    cx, cy = center
    rim = radius + rim_pad
    x0 = max(0, int(math.floor(cx - rim - 1.0)))
    x1 = min(width, int(math.ceil(cx + rim + 1.0)))
    y0 = max(0, int(math.floor(cy - rim - 1.0)))
    y1 = min(height, int(math.ceil(cy + rim + 1.0)))
    edge = 0.6 if rim_pad < 1.8 else 0.7
    for y in range(y0, y1):
        dy = (y + 0.5) - cy
        for x in range(x0, x1):
            dx = (x + 0.5) - cx
            dist = metric(dx, dy)
            if dist >= rim + 1.0:
                continue
            outer_cov = _smoothstep(rim + edge, rim - edge, dist)
            inner_t = _smoothstep(radius + edge, radius - edge, dist)
            rgb = _lerp_rgb(NAVY_OUT, shade(dx, dy, dist), inner_t)
            _blend_px(buf, width, x, y, (*rgb, clamp_byte(outer_cov * 255.0)))


def _shade_rivet(radius: float, dx: float, dy: float) -> RGB:
    nx = dx / max(1.0, radius)
    ny = dy / max(1.0, radius)
    nz = math.sqrt(max(0.0, 1.0 - min(1.0, nx * nx + ny * ny)))
    diffuse = clamp01(0.42 - 0.45 * nx - 0.50 * ny + 0.35 * nz)
    spec = pow(clamp01(0.55 - 0.55 * nx - 0.60 * ny + 0.30 * nz), 4.0)
    if diffuse >= 0.45:
        return _lerp_rgb(GOLD_MID, GOLD_HI, clamp01((diffuse - 0.45) * 1.8 + spec))
    return _lerp_rgb(GOLD_LO, GOLD_MID, diffuse / 0.45)


def _shade_diamond(radius: float, dx: float, dy: float, man: float) -> RGB:
    if dx <= 0.0 and dy <= 0.0:
        facet = _lerp_rgb(GOLD_HI, GOLD_MID, clamp01(man / radius * 0.55))
    elif dx >= 0.0 and dy >= 0.0:
        facet = _lerp_rgb(GOLD_MID, GOLD_LO, clamp01(0.35 + man / radius * 0.65))
    else:
        facet = _lerp_rgb(GOLD_HI, GOLD_MID, clamp01(0.45 + man / radius * 0.45))
    return _lerp_rgb(facet, GOLD_HI, _smoothstep(3.2, 0.0, man) * 0.75)


def _directional_luts(
    max_depth: int,
    make_bands: Callable[[float, float, float], tuple[tuple[float, RGBA], ...]],
) -> dict[str, list[bytes]]:
    """Build 8 directional SDF band LUTs (4 corners + 4 straight edges)."""
    # (light, fill_ty) for each zone so top-left catches highlight and bottom-right shades.
    zones = {
        "tl": (0.94, 0.04),
        "top": (0.86, 0.04),
        "tr": (0.58, 0.04),
        "left": (0.76, 0.50),
        "right": (0.30, 0.50),
        "bl": (0.50, 0.96),
        "bot": (0.18, 0.96),
        "br": (0.12, 0.96),
    }
    return {
        name: _build_band_lut(
            max_depth, lambda d, lt=light, ty=fty: make_bands(lt, ty, d)
        )
        for name, (light, fty) in zones.items()
    }


def _make_framed_bands(
    fill_pair: tuple[RGB, RGB],
    inner_stops: Callable[[float, float, RGB, RGB], tuple[tuple[float, RGBA], ...]],
) -> Callable[[float, float, float], tuple[tuple[float, RGBA], ...]]:
    top_rgb, bot_rgb = fill_pair

    def build(light: float, ty: float, depth: float) -> tuple[tuple[float, RGBA], ...]:
        base = _lerp_rgb(top_rgb, bot_rgb, ty)
        gold = _bevel_gold(light, depth)
        return (
            (0.0, (*NAVY_OUT, 255)),
            (4.0, (*gold, 255)),
            *inner_stops(light, ty, base, gold),
        )

    return build


def _draw_9slice_asset(
    width: int,
    height: int,
    radius: float,
    trim_w: int,
    body_fn: Callable[[float], RGBA],
    bands_fn: Callable[[float, float, float], tuple[tuple[float, RGBA], ...]],
    ornament: tuple[
        float, Callable[[bytearray, tuple[int, int], tuple[float, float]], None]
    ]
    | None = None,
) -> bytes:
    luts = _directional_luts(trim_w, bands_fn)
    buf = _render_9slice(width, height, radius, trim_w, body_fn, luts)
    if ornament is not None:
        inset, stamp = ornament
        for cy in (inset, height - inset):
            for cx in (inset, width - inset):
                stamp(buf, (width, height), (cx, cy))
    return encode_png(width, height, buf, rgba=True)


def _panel_inner(
    _light: float, _ty: float, fill_rgb: RGB, gold: RGB
) -> tuple[tuple[float, RGBA], ...]:
    return (
        (12.5, (*_lerp_rgb(gold, GOLD_LO, 0.35), 255)),
        (16.0, (*NAVY_OUT, 238)),
        (20.0, (*AZURE_LINE, 185)),
        (24.0, (*fill_rgb, 224)),
    )


def _draw_panel_9slice(width: int = 256, height: int = 256) -> bytes:
    """Sapphire translucent 4x panel with smooth rounded bevel, azure trim, and brass rivets."""
    return _draw_9slice_asset(
        width,
        height,
        10.0,
        26,
        lambda ty: (*_lerp_rgb(PANEL_TOP, PANEL_BOT, ty), 224),
        _make_framed_bands((PANEL_TOP, PANEL_BOT), _panel_inner),
        (
            30.5,
            lambda buf, size, center: _stamp_ornament(
                buf,
                size,
                center,
                5.2,
                1.4,
                math.hypot,
                lambda dx, dy, _d: _shade_rivet(5.2, dx, dy),
            ),
        ),
    )


def _dialog_body(ty: float) -> RGBA:
    base_rgb = _lerp_rgb(DIALOG_TOP, DIALOG_BOT, ty)
    sheen = max(0.0, 1.0 - ty * 3.2) * 0.10
    return (
        clamp_byte(base_rgb[0] + 58 * sheen),
        clamp_byte(base_rgb[1] + 92 * sheen),
        clamp_byte(base_rgb[2] + 135 * sheen),
        234,
    )


def _dialog_bands(
    light: float, ty: float, depth: float
) -> tuple[tuple[float, RGBA], ...]:
    base_rgb = _lerp_rgb(DIALOG_TOP, DIALOG_BOT, ty)
    gold = _bevel_gold(light, depth)
    inner_gold = _bevel_gold(light, max(4.0, depth - 24.0))
    return (
        (0.0, (*NAVY_OUT, 255)),
        (4.0, (*gold, 255)),
        (16.0, (*NAVY_OUT, 245)),
        (20.0, (*base_rgb, 238)),
        (24.0, (*FILIGREE, 205)),
        (28.0, (*inner_gold, 226)),
        (32.0, (*NAVY_OUT, 224)),
        (36.0, _dialog_body(ty)),
    )


def _draw_dialog_frame_9slice(width: int = 384, height: int = 384) -> bytes:
    """Ornate midnight-cobalt 4x dialog frame with double gold trim, filigree, and diamonds."""
    return _draw_9slice_asset(
        width,
        height,
        14.0,
        38,
        _dialog_body,
        _dialog_bands,
        (
            46.5,
            lambda buf, size, center: _stamp_ornament(
                buf,
                size,
                center,
                10.5,
                2.0,
                lambda dx, dy: abs(dx) + abs(dy),
                lambda dx, dy, d: _shade_diamond(10.5, dx, dy, d),
            ),
        ),
    )


def _gauge_body(ty: float) -> RGBA:
    trough = _lerp_rgb(TROUGH_TOP, TROUGH_BOT, ty)
    gloss = _smoothstep(0.18, 0.30, ty) * (1.0 - _smoothstep(0.32, 0.52, ty)) * 0.14
    return (*_lerp_rgb(trough, FILIGREE, gloss), 232)


def _draw_gauge_bar_9slice(width: int = 192, height: int = 64) -> bytes:
    """Recessed 4x dark-slate trough with smooth brass rim and subtle inner gloss."""
    return _draw_9slice_asset(
        width,
        height,
        6.0,
        14,
        _gauge_body,
        lambda light, ty, depth: (
            (0.0, (*NAVY_OUT, 255)),
            (
                4.0,
                (
                    *_bevel_gold(
                        light, depth, GAUGE_GOLD_HI, GAUGE_GOLD_MID, GAUGE_GOLD_LO
                    ),
                    255,
                ),
            ),
            (8.5, (*NAVY_OUT, 240)),
            (12.0, _gauge_body(ty)),
        ),
    )


def _prepare_edges(
    verts: tuple[tuple[float, float], ...],
) -> tuple[tuple[float, float, float, float, float, float, float], ...]:
    edges = []
    n = len(verts)
    for i in range(n):
        ax, ay = verts[i]
        bx, by = verts[(i + 1) % n]
        vx, vy = bx - ax, by - ay
        inv_d2 = 1.0 / (vx * vx + vy * vy)
        inv_dy = 1.0 / (by - ay) if by != ay else 0.0
        edges.append((ax, ay, bx, by, vx, vy, inv_d2, inv_dy))
    return tuple(edges)


def _cursor_sdf(
    px: float,
    py: float,
    edges: tuple[tuple[float, float, float, float, float, float, float, float], ...],
) -> float:
    min_d2 = 1e9
    inside = False
    for ax, ay, bx, by, vx, vy, inv_d2, inv_dy in edges:
        wx, wy = px - ax, py - ay
        proj = (wx * vx + wy * vy) * inv_d2
        proj = 0.0 if proj < 0.0 else (1.0 if proj > 1.0 else proj)
        dx, dy = wx - vx * proj, wy - vy * proj
        d2 = dx * dx + dy * dy
        if d2 < min_d2:
            min_d2 = d2
        if (ay > py) != (by > py) and px < ax + (py - ay) * (bx - ax) * inv_dy:
            inside = not inside
    dist = math.sqrt(min_d2)
    return -dist if inside else dist


def _shade_cursor(
    t: float, facet_t: float, ridge_y: float, sdf: float, outline_w: float
) -> bytes | None:
    fill_t = _smoothstep(0.6, -0.6, sdf)
    out_cov = _smoothstep(outline_w + 0.7, outline_w - 0.7, sdf)
    alpha = clamp_byte((240.0 + 15.0 * fill_t) * out_cov)
    if alpha == 0:
        return None
    upper = _lerp_rgb(CURSOR_HI, CURSOR_MID, t * 0.70)
    lower = _lerp_rgb(CURSOR_MID, CURSOR_LO, 0.35 + t * 0.45)
    rgb = _lerp_rgb(upper, lower, facet_t)
    if ridge_y > 0.0:
        rgb = _lerp_rgb(rgb, CURSOR_HI, ridge_y * (1.0 - t * 0.25) * 0.85)
    final_rgb = _lerp_rgb(NAVY_OUT, rgb, fill_t)
    return bytes((*final_rgb, alpha))


def _draw_cursor_accent(width: int = 128, height: int = 128) -> bytes:
    """Faceted 4x gold and ivory pointing arrow with anti-aliased 4px dark-navy outline."""
    buf = bytearray(width * height * 4)
    tip_x, base_x, mid_y, max_half_h = 108.0, 20.0, height * 0.5, 42.0
    outline_w = 4.0
    inv_span = 1.0 / (tip_x - base_x)
    edges = _prepare_edges(
        (
            (base_x, mid_y - max_half_h),
            (tip_x, mid_y),
            (base_x, mid_y + max_half_h),
            (base_x + 16.8, mid_y),
        )
    )
    y0 = max(0, int(mid_y - max_half_h - outline_w - 2))
    y1 = min(height, int(mid_y + max_half_h + outline_w + 3))
    x0 = max(0, int(base_x - outline_w - 2.0))

    for y in range(y0, y1):
        py = y + 0.5
        dy_mid = py - mid_y
        abs_dy = abs(dy_mid)
        x1 = min(
            width,
            int(tip_x - (abs_dy / max_half_h) * (tip_x - base_x) + outline_w + 6.0) + 1,
        )
        facet_t = _smoothstep(-1.2, 1.2, dy_mid)
        ridge_y = _smoothstep(3.2, 0.0, abs_dy)
        row_base = y * width * 4
        for x in range(x0, x1):
            px = x + 0.5
            sdf = _cursor_sdf(px, py, edges)
            if sdf >= outline_w + 1.0:
                continue
            pixel = _shade_cursor(
                clamp01((px - base_x) * inv_span), facet_t, ridge_y, sdf, outline_w
            )
            if pixel is not None:
                buf[row_base + x * 4 : row_base + x * 4 + 4] = pixel

    return encode_png(width, height, buf, rgba=True)


def _vignette_axis(size: int, deadzone: float, weight: float) -> list[float]:
    span = 1.0 - deadzone
    values = [0.0] * size
    for i in range(size):
        norm = abs((i + 0.5) / size * 2.0 - 1.0)
        if norm > deadzone:
            edge = (norm - deadzone) / span
            values[i] = edge * edge * weight
    return values


def _vignette_row(
    xs: range, hx_sq: list[float], yv: float, bayer_row: tuple[float, ...]
) -> bytes:
    r, g, b = VIGNETTE_RGB
    out = bytearray(len(xs) * 4)
    for i, x in enumerate(xs):
        strength = hx_sq[x] + yv
        if strength <= 0.0:
            continue
        if strength > 1.0:
            strength = 1.0
        alpha = int(strength * 42.0 + bayer_row[x & 3] + 0.5)
        if alpha > 0:
            off = i * 4
            out[off] = r
            out[off + 1] = g
            out[off + 2] = b
            out[off + 3] = 255 if alpha > 255 else alpha
    return bytes(out)


def _draw_safe_vignette(width: int = 512, height: int = 256) -> bytes:
    """Banding-free 4x ultrawide peripheral vignette leaving the central safe zone clear."""
    buf = bytearray(width * height * 4)
    hx_sq = _vignette_axis(width, 0.68, 0.85)
    hy_sq = _vignette_axis(height, 0.78, 0.45)
    left_end = next((x for x, v in enumerate(hx_sq) if v == 0.0), width)
    right_start = width - left_end
    # Middle rows (hy_sq == 0) repeat every 4 rows due to 4x4 Bayer dither.
    mid_left = [
        _vignette_row(range(left_end), hx_sq, 0.0, _BAYER4[k]) for k in range(4)
    ]
    mid_right = [
        _vignette_row(range(right_start, width), hx_sq, 0.0, _BAYER4[k])
        for k in range(4)
    ]
    full_xs = range(width)
    stride = width * 4
    left_bytes = left_end * 4
    right_off = right_start * 4

    for y in range(height):
        yv = hy_sq[y]
        row_start = y * stride
        if yv > 0.0:
            buf[row_start : row_start + stride] = _vignette_row(
                full_xs, hx_sq, yv, _BAYER4[y & 3]
            )
        else:
            k = y & 3
            buf[row_start : row_start + left_bytes] = mid_left[k]
            buf[row_start + right_off : row_start + stride] = mid_right[k]

    return encode_png(width, height, buf, rgba=True)


def generate_hud_assets(*, pure_python: bool = False) -> dict[str, bytes]:
    """Return canonical deterministic 4x HiDPI PNG bytes for all widescreen HUD skins."""
    del pure_python
    return {
        "assets/ui/panel_9slice.png": _draw_panel_9slice(),
        "assets/ui/dialog_frame_9slice.png": _draw_dialog_frame_9slice(),
        "assets/ui/gauge_bar_9slice.png": _draw_gauge_bar_9slice(),
        "assets/ui/cursor_accent.png": _draw_cursor_accent(),
        "assets/ui/safe_vignette.png": _draw_safe_vignette(),
    }


def write_hud_assets(
    out_dir: Path, *, pack_path: Path | None = None
) -> dict[str, bytes]:
    assets = generate_hud_assets()
    for rel, data in sorted(assets.items()):
        target = out_dir / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
    if pack_path is not None:
        entries: dict[str, bytes] = {}
        for name in ("mod.toml", "hud_layout.toml", "theme.toml", "README.md"):
            entries[name] = (PACK_ROOT / name).read_bytes()
        entries.update(assets)
        pack_path.parent.mkdir(parents=True, exist_ok=True)
        write_pack(pack_path, entries)
    return assets


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "output", type=Path, help="Output directory for assets/ui/*.png"
    )
    parser.add_argument(
        "--pack",
        type=Path,
        default=None,
        help="Optional output path for standalone widescreen-hud.zip",
    )
    args = parser.parse_args(argv)
    assets = write_hud_assets(args.output, pack_path=args.pack)
    for rel, data in sorted(assets.items()):
        print(f"{args.output / rel} ({len(data)} bytes)")
    if args.pack is not None:
        print(args.pack)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
