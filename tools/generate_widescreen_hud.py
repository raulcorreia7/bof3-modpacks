#!/usr/bin/env python3
"""Deterministic generator for original widescreen UI and HUD 9-slice PNG skins.

Creates crisp azure, gold, and brass RGBA UI assets with zero retail data or rips.
Reuses the canonical pure-Python deterministic PNG encoder from `tools.modernize_assets`
so output bytes are identical across platforms and Python/Pillow builds.
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from pack_writer import write_pack
from tools.modernize_assets import clamp01, clamp_byte, encode_png

PACK_ROOT = ROOT / "packs" / "widescreen-hud"

ASSET_SPECS: dict[str, tuple[int, int]] = {
    "assets/ui/panel_9slice.png": (64, 64),
    "assets/ui/dialog_frame_9slice.png": (96, 96),
    "assets/ui/gauge_bar_9slice.png": (48, 16),
    "assets/ui/cursor_accent.png": (32, 32),
    "assets/ui/safe_vignette.png": (128, 64),
}


def _lerp(a: float, b: float, t: float) -> float:
    return a + (b - a) * t


def _lerp_rgb(
    c0: tuple[int, int, int], c1: tuple[int, int, int], t: float
) -> tuple[int, int, int]:
    u = clamp01(t)
    return (
        clamp_byte(_lerp(c0[0], c1[0], u)),
        clamp_byte(_lerp(c0[1], c1[1], u)),
        clamp_byte(_lerp(c0[2], c1[2], u)),
    )


def _set_px(
    buf: bytearray, width: int, x: int, y: int, r: int, g: int, b: int, a: int
) -> None:
    idx = (y * width + x) * 4
    buf[idx] = r
    buf[idx + 1] = g
    buf[idx + 2] = b
    buf[idx + 3] = a


def _draw_panel_9slice(width: int = 64, height: int = 64) -> bytes:
    """Sapphire translucent panel with double antique-gold bevel and brass rivets."""
    buf = bytearray(width * height * 4)
    top_fill = (19, 41, 74)  # #13294A
    bot_fill = (11, 26, 51)  # #0B1A33
    navy_out = (5, 11, 22)  # #050B16
    gold_hi = (240, 217, 138)  # #F0D98A
    gold_mid = (216, 180, 90)  # #D8B45A
    gold_lo = (122, 92, 34)  # #7A5C22
    azure_line = (58, 110, 165)  # #3A6EA5

    for y in range(height):
        ty = y / max(1, height - 1)
        fill_rgb = _lerp_rgb(top_fill, bot_fill, ty)
        for x in range(width):
            dx = min(x, width - 1 - x)
            dy = min(y, height - 1 - y)
            edge = min(dx, dy)
            # Round outer 2px corners cleanly.
            if dx + dy < 2:
                continue
            if edge == 0 or dx + dy == 2:
                _set_px(buf, width, x, y, *navy_out, 255)
            elif edge == 1:
                rgb = gold_hi if (x <= y and x + y < width - 1) or y < 2 else gold_mid
                if y >= height - 2 or x >= width - 2:
                    rgb = gold_lo
                _set_px(buf, width, x, y, *rgb, 255)
            elif edge == 2:
                _set_px(buf, width, x, y, *gold_mid, 255)
            elif edge == 3:
                _set_px(buf, width, x, y, *gold_lo, 255)
            elif edge == 4:
                _set_px(buf, width, x, y, *navy_out, 235)
            elif edge == 5:
                _set_px(buf, width, x, y, *azure_line, 180)
            else:
                _set_px(buf, width, x, y, *fill_rgb, 224)

    # Brass corner rivets centered within the 12px border corners.
    for ry in (7, height - 8):
        for rx in (7, width - 8):
            _set_px(buf, width, rx, ry, *gold_hi, 255)
            _set_px(buf, width, rx + 1, ry, *gold_mid, 255)
            _set_px(buf, width, rx, ry + 1, *gold_mid, 255)
            _set_px(buf, width, rx + 1, ry + 1, *gold_lo, 255)

    return encode_png(width, height, buf, rgba=True)


def _draw_dialog_frame_9slice(width: int = 96, height: int = 96) -> bytes:
    """Ornate midnight-cobalt dialog frame with double gold trim and diamond corners."""
    buf = bytearray(width * height * 4)
    top_fill = (14, 31, 58)  # #0E1F3A
    bot_fill = (8, 19, 38)  # #081326
    navy_out = (5, 11, 22)
    gold_hi = (240, 217, 138)
    gold_mid = (216, 180, 90)
    gold_lo = (122, 92, 34)
    filigree = (86, 139, 196)

    for y in range(height):
        ty = y / max(1, height - 1)
        fill_rgb = _lerp_rgb(top_fill, bot_fill, ty)
        for x in range(width):
            dx = min(x, width - 1 - x)
            dy = min(y, height - 1 - y)
            edge = min(dx, dy)
            if dx + dy < 3:
                continue
            if edge == 0 or dx + dy == 3:
                _set_px(buf, width, x, y, *navy_out, 255)
            elif edge == 1:
                rgb = gold_hi if (y < 2 or x < 2) else gold_mid
                if y >= height - 2 or x >= width - 2:
                    rgb = gold_lo
                _set_px(buf, width, x, y, *rgb, 255)
            elif edge == 2:
                _set_px(buf, width, x, y, *gold_mid, 255)
            elif edge == 3:
                _set_px(buf, width, x, y, *gold_lo, 255)
            elif edge == 4:
                _set_px(buf, width, x, y, *navy_out, 245)
            elif edge == 5:
                _set_px(buf, width, x, y, *fill_rgb, 238)
            elif edge == 6:
                _set_px(buf, width, x, y, *filigree, 200)
            elif edge == 7:
                _set_px(buf, width, x, y, *gold_mid, 220)
            elif edge == 8:
                _set_px(buf, width, x, y, *navy_out, 220)
            else:
                sheen = max(0.0, 1.0 - ty * 3.2) * 0.10
                r = clamp_byte(fill_rgb[0] + 58 * sheen)
                g = clamp_byte(fill_rgb[1] + 92 * sheen)
                b = clamp_byte(fill_rgb[2] + 135 * sheen)
                _set_px(buf, width, x, y, r, g, b, 234)

    # Notched diamond corner inlays inside the 16px border.
    for cy in (11, height - 12):
        for cx in (11, width - 12):
            for oy in range(-2, 3):
                for ox in range(-2, 3):
                    man = abs(ox) + abs(oy)
                    if man == 0:
                        _set_px(buf, width, cx + ox, cy + oy, *gold_hi, 255)
                    elif man == 1:
                        _set_px(buf, width, cx + ox, cy + oy, *gold_mid, 255)
                    elif man == 2:
                        _set_px(buf, width, cx + ox, cy + oy, *gold_lo, 255)

    return encode_png(width, height, buf, rgba=True)


def _draw_gauge_bar_9slice(width: int = 48, height: int = 16) -> bytes:
    """Recessed dark-slate trough with slim brass rim for HP, AP, and EX bars."""
    buf = bytearray(width * height * 4)
    navy_out = (5, 11, 22)
    gold_hi = (232, 202, 120)
    gold_mid = (196, 158, 76)
    gold_lo = (108, 82, 30)
    trough_top = (10, 18, 32)
    trough_bot = (20, 34, 58)

    for y in range(height):
        ty = y / max(1, height - 1)
        for x in range(width):
            dx = min(x, width - 1 - x)
            dy = min(y, height - 1 - y)
            edge = min(dx, dy)
            if dx + dy < 1:
                continue
            if edge == 0:
                _set_px(buf, width, x, y, *navy_out, 255)
            elif edge == 1:
                rgb = gold_hi if y == 1 else (gold_lo if y == height - 2 else gold_mid)
                _set_px(buf, width, x, y, *rgb, 255)
            elif edge == 2:
                _set_px(buf, width, x, y, *navy_out, 240)
            else:
                rgb = _lerp_rgb(trough_top, trough_bot, ty)
                _set_px(buf, width, x, y, *rgb, 232)

    return encode_png(width, height, buf, rgba=True)


def _draw_cursor_accent(width: int = 32, height: int = 32) -> bytes:
    """Faceted gold and ivory pointing arrow with dark-navy outline."""
    buf = bytearray(width * height * 4)
    navy_out = (5, 11, 22)
    gold_hi = (248, 236, 192)
    gold_mid = (231, 195, 106)
    gold_lo = (138, 102, 36)

    tip_x = 27.0
    base_x = 5.0
    mid_y = (height - 1) * 0.5
    max_half_h = 10.5

    def inside_arrow(px: float, py: float) -> tuple[bool, float]:
        if px < base_x or px > tip_x:
            return False, 0.0
        t = (px - base_x) / (tip_x - base_x)
        half_h = max_half_h * (1.0 - t)
        notch = 4.2 * (1.0 - min(1.0, abs(py - mid_y) / max(1.0, max_half_h)))
        if px < base_x + notch:
            return False, t
        return abs(py - mid_y) <= half_h, t

    for y in range(height):
        for x in range(width):
            inside, t = inside_arrow(float(x), float(y))
            if inside:
                if y < mid_y:
                    rgb = _lerp_rgb(gold_hi, gold_mid, t * 0.7)
                else:
                    rgb = _lerp_rgb(gold_mid, gold_lo, 0.35 + t * 0.45)
                if abs(y - mid_y) < 1.0:
                    rgb = gold_hi
                _set_px(buf, width, x, y, *rgb, 255)
                continue
            # 1px dark-navy outline around silhouette for legibility over any background.
            border = False
            for oy in (-1, 0, 1):
                for ox in (-1, 0, 1):
                    if ox == 0 and oy == 0:
                        continue
                    nb_in, _ = inside_arrow(float(x + ox), float(y + oy))
                    if nb_in:
                        border = True
                        break
                if border:
                    break
            if border:
                _set_px(buf, width, x, y, *navy_out, 240)

    return encode_png(width, height, buf, rgba=True)


def _draw_safe_vignette(width: int = 128, height: int = 64) -> bytes:
    """Subtle ultrawide peripheral vignette leaving the entire central safe zone clear."""
    buf = bytearray(width * height * 4)
    edge_rgb = (6, 12, 24)
    for y in range(height):
        ny = abs((y + 0.5) / height * 2.0 - 1.0)
        for x in range(width):
            nx = abs((x + 0.5) / width * 2.0 - 1.0)
            # Keep central safe zone strictly transparent (alpha = 0).
            hx = max(0.0, (nx - 0.68) / 0.32)
            hy = max(0.0, (ny - 0.78) / 0.22)
            strength = min(1.0, hx * hx * 0.85 + hy * hy * 0.45)
            alpha = clamp_byte(strength * 42.0)
            if alpha > 0:
                _set_px(buf, width, x, y, *edge_rgb, alpha)
    return encode_png(width, height, buf, rgba=True)


def generate_hud_assets(*, pure_python: bool = False) -> dict[str, bytes]:
    """Return canonical deterministic PNG bytes for all widescreen HUD skins."""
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
        help="Optional output path for standalone widescreen-hud.pk4",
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
