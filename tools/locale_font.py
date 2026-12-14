# /// script
# requires-python = ">=3.11"
# dependencies = ["fonttools==4.62.1", "pillow==12.2.0"]
# ///
"""Generate the locale pack's 8×16 or 16×16 bitmap glyphs and font license.

From the pack checkout, install noto-fonts-cjk and noto-fonts, then run:
    uv run --script tools/locale_font.py
    uv run --script tools/locale_font.py --check

Pass locale names to limit generation. Override installed paths with --font,
--sans-font and --ofl. Each face supplies its own copyright notice. The
same OFL 1.1 text is included with all generated bitmap files.

For byte-identical regeneration, use these Regular font inputs:
    Noto Sans CJK 2.004 (noto-fonts-cjk 20240730-1)
    SHA-256 b76b0433203017ca80401b2ee0dd69350349871c4b19d504c34dbdd80541690a
    Noto Sans 2.015
    SHA-256 478c558ea716033cd60c03438f628dfa75694dcf6b5f6d505a2f05fd2b4f3823
"""

import argparse
import tomllib
import unicodedata
from pathlib import Path

from fontTools.ttLib import TTCollection, TTFont, TTLibError
from PIL import Image, ImageDraw, ImageFont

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
BASELINE = 14
INK_THRESHOLD = 96


def catalog_codepoints(path: Path) -> list[int]:
    with path.open("rb") as source:
        catalog = tomllib.load(source)
    strings = catalog.get("strings")
    if catalog.get("version") != 1 or not isinstance(strings, dict):
        raise ValueError(f"{path}: expected a v1 [strings] catalog")
    points = set()
    for key, value in strings.items():
        if not isinstance(value, str):
            raise TypeError(f"{path}: {key} must be a string")
        points.update(ord(character) for character in value if not character.isascii())
    return sorted(points)


def glyph_bitmap(
    character: str, fonts: list[ImageFont.FreeTypeFont], narrow: bool
) -> str:
    if narrow:
        # Keep a common baseline, x-height and descender space for Latin Extended
        # and Cyrillic. A full-width cell would space these like CJK ideographs.
        font = fonts[0]
        left, _, right, _ = font.getbbox(character, anchor="ls")
        canvas = Image.new("L", (max(8, right - left + 1), 19))
        ImageDraw.Draw(canvas).text(
            (-left, BASELINE), character, fill=255, font=font, anchor="ls"
        )
        image = canvas.resize((8, SIZE), Image.Resampling.BOX)
    else:
        for font in fonts:
            left, top, right, bottom = font.getbbox(character, anchor="ls")
            width = right - left
            if width <= SIZE and BASELINE + top >= 0 and BASELINE + bottom <= SIZE:
                break
        else:
            raise ValueError(
                f"U+{ord(character):04X} does not fit the {SIZE}×{SIZE} cell"
            )
        image = Image.new("L", (SIZE, SIZE))
        origin = ((SIZE - width) // 2 - left, BASELINE)
        ImageDraw.Draw(image).text(origin, character, fill=255, font=font, anchor="ls")
    rows = []
    for y in range(SIZE):
        bits = 0
        for x in range(image.width):
            bits = (bits << 1) | (image.getpixel((x, y)) >= INK_THRESHOLD)
        rows.append(bits)
    if not any(rows) and unicodedata.category(character) != "Zs":
        raise ValueError(f"U+{ord(character):04X} rendered without visible pixels")
    return "".join(f"{row:0{image.width // 4}X}" for row in rows)


def load_face(font_path: Path, family: str) -> tuple[int, str, set[int]]:
    if font_path.suffix.lower() == ".ttc":
        fonts = TTCollection(font_path, lazy=True)
    else:
        fonts = TTFont(font_path, lazy=True)
    try:
        faces = fonts.fonts if isinstance(fonts, TTCollection) else [fonts]
        for face_index, face in enumerate(faces):
            names = face["name"]
            if names.getDebugName(1) != family or names.getDebugName(2) != "Regular":
                continue
            copyright_notice = names.getDebugName(0)
            license_notice = names.getDebugName(13) or ""
            if not copyright_notice or "SIL Open Font License" not in license_notice:
                raise ValueError(
                    f"{font_path}: missing copyright or OFL attribution for {family}"
                )
            return face_index, copyright_notice.strip(), set(face.getBestCmap())
    finally:
        fonts.close()
    raise ValueError(f"{font_path}: missing {family} Regular face")


def render_locale(
    assets: Path,
    family: str,
    font_path: Path,
    license_text: str,
) -> tuple[bytes, bytes, int]:
    face_index, copyright_notice, cmap = load_face(font_path, family)
    points = catalog_codepoints(assets / "localization.toml")
    missing = ", ".join(f"U+{point:04X}" for point in points if point not in cmap)
    if missing:
        raise ValueError(f"{assets}: {family} has no glyphs for {missing}")

    fonts = [
        ImageFont.truetype(
            font_path, size, index=face_index, layout_engine=ImageFont.Layout.BASIC
        )
        for size in range(SIZE, 7, -1)
    ]
    lines = ["# Generated by tools/locale_font.py. See FONT-LICENSE.txt."]
    narrow = family == "Noto Sans"
    for point in points:
        lines.append(f"{point:04X}:{glyph_bitmap(chr(point), fonts, narrow)}")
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
    try:
        license_text = args.ofl.read_text(encoding="utf-8")
        if "SIL OPEN FONT LICENSE Version 1.1" not in license_text:
            raise ValueError(f"{args.ofl}: missing OFL 1.1 license text")
        outputs = []
        for locale in locales:
            assets = args.locales_dir / locale / "assets"
            family = LOCALES[locale]
            font_path = args.sans_font if family == "Noto Sans" else args.font
            bitmap, license_bytes, count = render_locale(
                assets, family, font_path, license_text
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
    except (OSError, TypeError, ValueError, TTLibError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
