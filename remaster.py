"""Build the optional Enhanced profile and private US font pack in a new folder."""

import argparse
import hashlib
from collections.abc import Iterator
from pathlib import Path

from pack_writer import write_pack

ROOT = Path(__file__).resolve().parent

FIRST = Path("BIN/ETC/FIRST.EMI")
FIRST_SHA256 = "027304b084fe89c9fdcf384148a2eb85cce1f8166d119d37d189f33bd2dd1a8c"
FONT_OFFSET = 0x12000
PAGE_SIZE = 0x8000


def glyph_cells() -> Iterator[tuple[int, int, int]]:
    """US glyph cells (x, y, height), following the four bof3-tools font layouts."""
    letters = (*range(65, 91), *range(97, 123))
    common = (*range(48, 63), *letters, 92, 93, 142, 143)
    for origin, height, codes in ((72, 12, (*common, 139, 141)), (120, 8, common)):
        for code in codes:
            row, column = divmod(code - 48, 31)
            yield column * 8, origin + row * height, height
    for code in (33, 40, 41, *range(43, 58), 63, *range(65, 91)):
        row, column = divmod(code - 32, 32)
        yield column * 8, row * 8, 8
    for x in range(176, 256, 8):
        yield x, 208, 8


def sharpen_font(page: bytes) -> bytes:
    """Lift middle ink levels without moving glyphs or changing the shadow or clear index."""
    if len(page) != PAGE_SIZE:
        raise ValueError("Expected a complete 4-bit font page")
    result = bytearray(page)
    # FIRST entry 3 stores two 128 by 32 texel tiles per tile row, low nibble first.
    ink = bytes.maketrans(bytes([2, 3, 4]), bytes([1, 2, 3]))
    pairs = bytes(ink[b & 15] | (ink[b >> 4] << 4) for b in range(256))
    for x, top, height in glyph_cells():
        for y in range(top, top + height):
            tile = (y // 32) * 2 + x // 128
            offset = tile * 2048 + (y % 32) * 64 + (x % 128) // 2
            result[offset : offset + 4] = page[offset : offset + 4].translate(pairs)
    return bytes(result)


def font_entries(disc: Path) -> dict[str, bytes]:
    with (disc / FIRST).open("rb") as source:
        archive = source.read(329728 + 1)
    if hashlib.sha256(archive).hexdigest() != FIRST_SHA256:
        raise ValueError("Expected an unmodified US BIN/ETC/FIRST.EMI")
    page = archive[FONT_OFFSET : FONT_OFFSET + PAGE_SIZE]
    manifest = f'''[[entries]]
archive = "{FIRST.as_posix()}"
entry = 3
sha256 = "{hashlib.sha256(page).hexdigest()}"
file = "assets/font.img"
'''
    return {
        "assets/entries.toml": manifest.encode(),
        "assets/font.img": sharpen_font(page),
    }


def profile_entries(light: bool) -> dict[str, bytes]:
    recipe = ROOT / "remaster"
    return {
        "mod.toml": (recipe / "mod.toml").read_bytes(),
        "profile.toml": (
            recipe / ("light.toml" if light else "profile.toml")
        ).read_bytes(),
    }


def generate(disc: Path, output: Path, light: bool) -> None:
    output = output.resolve()
    if any((folder / ".git").exists() for folder in (output, *output.parents)):
        raise ValueError("Choose a private output folder outside any repository")
    if output.is_relative_to(disc.resolve()):
        raise ValueError("Choose an output folder outside your extracted disc")
    assets = font_entries(disc)
    profile = profile_entries(light)
    output.mkdir(parents=True, mode=0o700)
    mods = output / "mods"
    mods.mkdir()
    write_pack(output / "private-font.pk4", assets)
    write_pack(mods / "remaster.pk4", profile)
    print(f"Keep {output} private. Start Enhanced with")
    print(
        f'--mods-dir "{mods}" --mod remaster --asset-pack "{output / "private-font.pk4"}"'
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("disc", type=Path, help="Extracted US disc folder")
    parser.add_argument(
        "output", type=Path, help="New private folder outside any repository"
    )
    parser.add_argument(
        "--light", action="store_true", help="Render at 1x without texture scaling"
    )
    args = parser.parse_args()
    try:
        generate(args.disc, args.output, args.light)
    except (OSError, ValueError) as error:
        parser.error(str(error))
