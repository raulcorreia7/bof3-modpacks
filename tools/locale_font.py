#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-MITNC-1.0
"""Generate 8x16 or 16x16 bitmap glyphs and font licenses using pure stdlib + libfreetype.

Zero Pillow or fontTools dependencies. Requires Python 3.11+ and libfreetype.so.6:
    python3 tools/locale_font.py
    python3 tools/locale_font.py --check
"""

from __future__ import annotations

import argparse
import ctypes
import tomllib
import unicodedata
from pathlib import Path

LOCALES = {
    "ja-JP": "Noto Sans CJK JP",
    "zh-CN": "Noto Sans CJK SC",
    "ko-KR": "Noto Sans CJK KR",
    "zh-TW": "Noto Sans CJK TC",
    "ru-RU": "Noto Sans",
    "pl-PL": "Noto Sans",
}
ROOT = Path(__file__).resolve().parents[1]
FONT = Path("/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc")
SANS_FONT = Path("/usr/share/fonts/noto/NotoSans-Regular.ttf")
OFL = Path("/usr/share/licenses/noto-fonts-cjk/LICENSE")
SIZE = 16
NARROW_W = 8
BASELINE = 14
INK_THRESHOLD = 96

# FreeType constants and x86_64/lp64 struct offsets.
_FT_LOAD_RENDER = 4
_FT_FACE_OFF_NUM_FACES = 0
_FT_FACE_OFF_FAMILY = 40
_FT_FACE_OFF_STYLE = 48
_FT_FACE_OFF_GLYPH = 152
_FT_GLYPH_OFF_BITMAP = 152
_FT_GLYPH_OFF_LEFT = 192
_FT_GLYPH_OFF_TOP = 196
_FT_BITMAP_OFF_ROWS = 0
_FT_BITMAP_OFF_WIDTH = 4
_FT_BITMAP_OFF_PITCH = 8
_FT_BITMAP_OFF_BUFFER = 16


class _FTSfntName(ctypes.Structure):
    _fields_ = [
        ("platform_id", ctypes.c_ushort),
        ("encoding_id", ctypes.c_ushort),
        ("language_id", ctypes.c_ushort),
        ("name_id", ctypes.c_ushort),
        ("string", ctypes.POINTER(ctypes.c_ubyte)),
        ("string_len", ctypes.c_uint),
    ]


class _FreeType:
    """Thin ctypes wrapper around libfreetype.so.6."""

    def __init__(self) -> None:
        self.lib = ctypes.CDLL("libfreetype.so.6")
        self.lib.FT_Init_FreeType.argtypes = [ctypes.POINTER(ctypes.c_void_p)]
        self.lib.FT_Init_FreeType.restype = ctypes.c_int
        self.lib.FT_Done_FreeType.argtypes = [ctypes.c_void_p]
        self.lib.FT_Done_FreeType.restype = ctypes.c_int
        self.lib.FT_New_Face.argtypes = [
            ctypes.c_void_p,
            ctypes.c_char_p,
            ctypes.c_long,
            ctypes.POINTER(ctypes.c_void_p),
        ]
        self.lib.FT_New_Face.restype = ctypes.c_int
        self.lib.FT_Done_Face.argtypes = [ctypes.c_void_p]
        self.lib.FT_Done_Face.restype = ctypes.c_int
        self.lib.FT_Set_Pixel_Sizes.argtypes = [
            ctypes.c_void_p,
            ctypes.c_uint,
            ctypes.c_uint,
        ]
        self.lib.FT_Set_Pixel_Sizes.restype = ctypes.c_int
        self.lib.FT_Get_Char_Index.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
        self.lib.FT_Get_Char_Index.restype = ctypes.c_uint
        self.lib.FT_Load_Char.argtypes = [
            ctypes.c_void_p,
            ctypes.c_ulong,
            ctypes.c_int32,
        ]
        self.lib.FT_Load_Char.restype = ctypes.c_int
        self.lib.FT_Render_Glyph.argtypes = [ctypes.c_void_p, ctypes.c_int]
        self.lib.FT_Render_Glyph.restype = ctypes.c_int
        self.lib.FT_Get_Sfnt_Name_Count.argtypes = [ctypes.c_void_p]
        self.lib.FT_Get_Sfnt_Name_Count.restype = ctypes.c_uint
        self.lib.FT_Get_Sfnt_Name.argtypes = [
            ctypes.c_void_p,
            ctypes.c_uint,
            ctypes.POINTER(_FTSfntName),
        ]
        self.lib.FT_Get_Sfnt_Name.restype = ctypes.c_int

        handle = ctypes.c_void_p()
        if self.lib.FT_Init_FreeType(ctypes.byref(handle)) != 0:
            raise RuntimeError("FT_Init_FreeType failed")
        self.handle = handle

    def close(self) -> None:
        if self.handle:
            self.lib.FT_Done_FreeType(self.handle)
            self.handle = ctypes.c_void_p()

    def open_face(self, path: Path, index: int) -> ctypes.c_void_p:
        face = ctypes.c_void_p()
        rc = self.lib.FT_New_Face(
            self.handle, str(path).encode("utf-8"), index, ctypes.byref(face)
        )
        if rc != 0:
            raise ValueError(f"{path}: FT_New_Face(index={index}) failed ({rc})")
        return face


def _read_c_str(face_addr: int, offset: int) -> str:
    ptr = ctypes.c_char_p.from_address(face_addr + offset).value
    return ptr.decode("utf-8", errors="replace") if ptr else ""


def _decode_sfnt_name(name: _FTSfntName) -> str:
    raw = ctypes.string_at(name.string, name.string_len)
    if name.platform_id == 3 or (name.platform_id == 0):
        return raw.decode("utf-16-be", errors="replace")
    return raw.decode("latin-1", errors="replace")


def _sfnt_names(ft: _FreeType, face: ctypes.c_void_p) -> dict[int, str]:
    count = ft.lib.FT_Get_Sfnt_Name_Count(face)
    found: dict[int, str] = {}
    entry = _FTSfntName()
    for i in range(count):
        if ft.lib.FT_Get_Sfnt_Name(face, i, ctypes.byref(entry)) != 0:
            continue
        if entry.name_id not in (0, 1, 2, 13):
            continue
        is_en = (entry.platform_id == 3 and entry.language_id == 0x0409) or (
            entry.platform_id == 1 and entry.language_id == 0
        )
        if entry.name_id not in found or is_en:
            text = _decode_sfnt_name(entry).strip()
            if text:
                found[entry.name_id] = text
    return found


def _collect_strings(node: object, path: Path, out: set[int]) -> None:
    if isinstance(node, dict):
        for key, value in node.items():
            if isinstance(value, dict):
                _collect_strings(value, path, out)
            elif isinstance(value, str):
                out.update(ord(ch) for ch in value if not ch.isascii())
            else:
                raise TypeError(f"{path}: {key} must be a string or table")


def catalog_codepoints(assets: Path) -> list[int]:
    """Scan all string values across localization.toml and game_data.toml."""
    points: set[int] = set()
    for filename in ("localization.toml", "game_data.toml"):
        path = assets / filename
        if not path.is_file():
            continue
        catalog = tomllib.loads(path.read_bytes().decode("utf-8"))
        if catalog.get("version") != 1:
            raise ValueError(f"{path}: expected version = 1")
        for key, value in catalog.items():
            if key == "version":
                continue
            if not isinstance(value, dict):
                raise TypeError(f"{path}: top-level {key} must be a table")
            _collect_strings(value, path, points)
    return sorted(points)


def _render_char(
    ft: _FreeType, face: ctypes.c_void_p, codepoint: int, px_size: int
) -> tuple[int, int, int, int, int, list[int]]:
    ft.lib.FT_Set_Pixel_Sizes(face, 0, px_size)
    if ft.lib.FT_Load_Char(face, codepoint, _FT_LOAD_RENDER) != 0:
        raise ValueError(f"U+{codepoint:04X}: FT_Load_Char failed")
    face_addr = face.value
    assert face_addr is not None
    slot_addr = ctypes.c_void_p.from_address(face_addr + _FT_FACE_OFF_GLYPH).value
    assert slot_addr is not None
    bmp_addr = slot_addr + _FT_GLYPH_OFF_BITMAP
    rows = ctypes.c_uint.from_address(bmp_addr + _FT_BITMAP_OFF_ROWS).value
    width = ctypes.c_uint.from_address(bmp_addr + _FT_BITMAP_OFF_WIDTH).value
    pitch = ctypes.c_int.from_address(bmp_addr + _FT_BITMAP_OFF_PITCH).value
    buf_ptr = ctypes.c_void_p.from_address(bmp_addr + _FT_BITMAP_OFF_BUFFER).value
    left = ctypes.c_int.from_address(slot_addr + _FT_GLYPH_OFF_LEFT).value
    top = ctypes.c_int.from_address(slot_addr + _FT_GLYPH_OFF_TOP).value
    data: list[int] = []
    if rows > 0 and width > 0 and buf_ptr:
        stride = abs(pitch)
        raw = ctypes.string_at(buf_ptr, rows * stride)
        for y in range(rows):
            row_start = (rows - 1 - y) * stride if pitch < 0 else y * stride
            data.extend(raw[row_start : row_start + width])
    return int(width), int(rows), int(left), int(top), int(width), data


def _downsample_gray(
    src: list[int], src_w: int, src_h: int, dst_w: int, dst_h: int
) -> list[int]:
    if src_w == 0 or src_h == 0:
        return [0] * (dst_w * dst_h)
    out = [0] * (dst_w * dst_h)
    for dy in range(dst_h):
        y0 = (dy * src_h) / dst_h
        y1 = ((dy + 1) * src_h) / dst_h
        iy0 = int(y0)
        iy1 = min(src_h, max(iy0 + 1, int(y1 + 0.9999)))
        for dx in range(dst_w):
            x0 = (dx * src_w) / dst_w
            x1 = ((dx + 1) * src_w) / dst_w
            ix0 = int(x0)
            ix1 = min(src_w, max(ix0 + 1, int(x1 + 0.9999)))
            acc = 0.0
            wt = 0.0
            for sy in range(iy0, iy1):
                wy = min(y1, sy + 1) - max(y0, sy)
                if wy <= 0.0:
                    continue
                row_off = sy * src_w
                for sx in range(ix0, ix1):
                    wx = min(x1, sx + 1) - max(x0, sx)
                    if wx <= 0.0:
                        continue
                    w = wx * wy
                    acc += src[row_off + sx] * w
                    wt += w
            out[dy * dst_w + dx] = round(acc / wt) if wt > 0.0 else 0
    return out


def _pack_rows(gray: list[int], cell_w: int, cell_h: int, codepoint: int) -> str:
    rows: list[int] = []
    for y in range(cell_h):
        bits = 0
        row_off = y * cell_w
        for x in range(cell_w):
            bits = (bits << 1) | (1 if gray[row_off + x] >= INK_THRESHOLD else 0)
        rows.append(bits)
    if not any(rows) and unicodedata.category(chr(codepoint)) != "Zs":
        raise ValueError(f"U+{codepoint:04X} rendered without visible pixels")
    hex_w = cell_w // 4
    return "".join(f"{row:0{hex_w}X}" for row in rows)


def glyph_bitmap(
    ft: _FreeType, face: ctypes.c_void_p, codepoint: int, narrow: bool
) -> str:
    if narrow:
        bw, bh, _left, top, _adv, data = _render_char(ft, face, codepoint, SIZE)
        canvas_w = max(NARROW_W, bw)
        canvas_h = 19
        canvas = [0] * (canvas_w * canvas_h)
        off_x = (canvas_w - bw) // 2
        off_y = BASELINE - top
        for y in range(bh):
            dy = off_y + y
            if 0 <= dy < canvas_h:
                for x in range(bw):
                    dx = off_x + x
                    if 0 <= dx < canvas_w:
                        canvas[dy * canvas_w + dx] = data[y * bw + x]
        scaled = _downsample_gray(canvas, canvas_w, canvas_h, NARROW_W, SIZE)
        return _pack_rows(scaled, NARROW_W, SIZE, codepoint)

    chosen: tuple[int, int, int, list[int]] | None = None
    for px_size in range(SIZE, 7, -1):
        bw, bh, _left, top, _adv, data = _render_char(ft, face, codepoint, px_size)
        if bw <= SIZE and BASELINE - top >= 0 and BASELINE - top + bh <= SIZE:
            chosen = (bw, bh, top, data)
            break
    if chosen is None:
        bw, bh, _left, top, _adv, data = _render_char(ft, face, codepoint, SIZE)
        scaled = _downsample_gray(data, bw, bh, SIZE, SIZE)
        return _pack_rows(scaled, SIZE, SIZE, codepoint)
    bw, bh, top, data = chosen
    cell = [0] * (SIZE * SIZE)
    off_x = (SIZE - bw) // 2
    off_y = BASELINE - top
    for y in range(bh):
        dy = off_y + y
        if 0 <= dy < SIZE:
            for x in range(bw):
                dx = off_x + x
                if 0 <= dx < SIZE:
                    cell[dy * SIZE + dx] = data[y * bw + x]
    return _pack_rows(cell, SIZE, SIZE, codepoint)


def load_face(
    ft: _FreeType, font_path: Path, family: str
) -> tuple[ctypes.c_void_p, str]:
    probe = ft.open_face(font_path, 0)
    probe_addr = probe.value
    assert probe_addr is not None
    num_faces = ctypes.c_long.from_address(probe_addr + _FT_FACE_OFF_NUM_FACES).value
    ft.lib.FT_Done_Face(probe)

    for face_index in range(max(1, num_faces)):
        face = ft.open_face(font_path, face_index)
        addr = face.value
        assert addr is not None
        names = _sfnt_names(ft, face)
        fam = names.get(1) or _read_c_str(addr, _FT_FACE_OFF_FAMILY)
        style = names.get(2) or _read_c_str(addr, _FT_FACE_OFF_STYLE)
        if fam != family or style != "Regular":
            ft.lib.FT_Done_Face(face)
            continue
        copyright_notice = names.get(0, "")
        license_notice = names.get(13, "")
        if not copyright_notice or "SIL Open Font License" not in license_notice:
            ft.lib.FT_Done_Face(face)
            raise ValueError(
                f"{font_path}: missing copyright or OFL attribution for {family}"
            )
        return face, copyright_notice
    raise ValueError(f"{font_path}: missing {family} Regular face")


def render_locale(
    ft: _FreeType,
    assets: Path,
    family: str,
    font_path: Path,
    license_text: str,
) -> tuple[bytes, bytes, int]:
    face, copyright_notice = load_face(ft, font_path, family)
    try:
        points = catalog_codepoints(assets)
        missing = [
            f"U+{pt:04X}" for pt in points if ft.lib.FT_Get_Char_Index(face, pt) == 0
        ]
        if missing:
            raise ValueError(
                f"{assets}: {family} has no glyphs for {', '.join(missing)}"
            )
        narrow = family == "Noto Sans"
        lines = [
            "# Generated by tools/locale_font.py. See FONT-LICENSE.txt.",
            *(
                f"{point:04X}:{glyph_bitmap(ft, face, point, narrow)}"
                for point in points
            ),
        ]
    finally:
        ft.lib.FT_Done_Face(face)
    source = (
        "https://github.com/notofonts/latin-greek-cyrillic"
        if family == "Noto Sans"
        else "https://github.com/notofonts/noto-cjk/tree/main/Sans"
    )
    notice = (
        "BOF3 locale bitmap glyphs\n\n"
        f"Rasterized from {family} Regular.\n"
        f"{copyright_notice}\n"
        f"Source: {source}\n\n"
        f"{license_text.rstrip()}\n"
    )
    return (
        ("\n".join(lines) + "\n").encode("ascii"),
        notice.encode("utf-8"),
        len(points),
    )


def main() -> None:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument(
        "locale",
        nargs="*",
        metavar="LOCALE",
        help=f"{', '.join(LOCALES)} (default: all)",
    )
    parser.add_argument(
        "--font", type=Path, default=FONT, help="Noto Sans CJK Regular TTC"
    )
    parser.add_argument(
        "--sans-font", type=Path, default=SANS_FONT, help="Noto Sans Regular TTF"
    )
    parser.add_argument("--ofl", type=Path, default=OFL, help="OFL 1.1 license text")
    parser.add_argument(
        "--locales-dir",
        type=Path,
        default=ROOT / "locales",
        help="root of the locale pack catalogs",
    )
    parser.add_argument(
        "--check", action="store_true", help="compare generated files without writing"
    )
    args = parser.parse_args()
    locales = tuple(dict.fromkeys(args.locale)) if args.locale else tuple(LOCALES)
    for locale in locales:
        if locale not in LOCALES:
            parser.error(f"unknown locale {locale!r}")
    ft = _FreeType()
    try:
        license_text = args.ofl.read_text(encoding="utf-8")
        if "SIL OPEN FONT LICENSE Version 1.1" not in license_text:
            raise ValueError(f"{args.ofl}: missing OFL 1.1 license text")
        outputs: list[tuple[Path, bytes]] = []
        for locale in locales:
            assets = args.locales_dir / locale / "assets"
            family = LOCALES[locale]
            font_path = args.sans_font if family == "Noto Sans" else args.font
            bitmap, license_bytes, count = render_locale(
                ft, assets, family, font_path, license_text
            )
            outputs.extend(
                [
                    (assets / "localization.hex", bitmap),
                    (assets / "FONT-LICENSE.txt", license_bytes),
                ]
            )
            print(f"{locale}: {count} bitmap glyphs")

        for path, data in outputs:
            if args.check:
                if not path.is_file() or path.read_bytes() != data:
                    raise ValueError(f"{path}: missing or out of date")
            else:
                path.write_bytes(data)
    except (OSError, RuntimeError, TypeError, ValueError) as error:
        parser.exit(1, f"{error}\n")
    finally:
        ft.close()


if __name__ == "__main__":
    main()
