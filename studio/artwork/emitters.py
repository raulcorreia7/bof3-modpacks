"""Build native Enhanced emission masks for individually reviewed USA draws.

Run `python -m studio emitters ROOT FRESH_OUTPUT` after indexing the captures.
Use FRESH_OUTPUT/edits with the Studio cook command. The contact sheet shows
the original, grayscale mask and isolated source colors in index order.

Keep this allowlist separate from the existing lamp and spark set in lamps.py.
The yellow planks in area 067 are roofing. The gold frames on area 184 windows
surround dark panes. Neither is a light source. Screens, overlays, glyphs,
skin, baked light on nearby stonework and uncertain mixed atlas cells stay
outside this set even when their brightness exceeds that of a flame.
"""

import argparse
import hashlib
import json
from pathlib import Path

from PIL import Image, ImageDraw

from ..textures import dimensions

# An exact draw allowlist. Equal dimensions, CLUTs or colors do not imply
# equal semantics. Keep this separate from edition-independent palette previews.
REVIEWED = {
    "lava": (
        "16x16-076dc0dff87841d6",
        "16x16-133348c64aaf3292",
        "16x16-1c716850644e4bdd",
        "16x16-1d274cfd7fb0e723",
        "16x16-2800e8126403707f",
        "16x16-3fbde82978e31aab",
        "16x16-591856320d051eb3",
        "16x16-5c326eb146b12633",
        "16x16-5d56e4fd1e0044e6",
        "16x16-5eac8c3ad1f7cd1b",
        "16x16-83e63f94a8733ee9",
        "16x16-9bb3393a31894261",
        "16x16-bc86c7e82b6a9225",
        "16x16-d17c0744371c2f3e",
        "16x16-d5a366b5029e865a",
        "16x16-f792f51ccf16ccf4",
        "16x16-1622426d4a4bc169",
        "16x16-31eb8e54bc0fad87",
        "16x16-394a76d9c897d00c",
        "16x16-3d195e65e8fc95b1",
        "16x16-3f729bc43f7267d3",
        "16x16-4cc4e6f08674d792",
        "16x16-6a3b50a1df64726e",
        "16x16-9992232d3d791713",
        "16x16-ae22dfbda0f69773",
        "16x16-cefee0aff6e27f9b",
        "16x16-f1c54dc1e1e8dada",
        "16x16-fd91378ee3c302ed",
        "16x16-fed3819fe2f41a2e",
        "16x16-152ffb488680f684",
        "16x16-40f599669d87c1c5",
        "16x16-e798abefebb1ce4a",
        "16x16-d6456d0164daadb2",
        "16x16-f436a94083cca12b",
        "16x16-5542d867af5f3a6f",
        "16x16-ac78376589ec4a4a",
        "16x16-9a5004ac05548446",
        "16x16-c215112a8ddd894b",
        "16x16-90ca5aeb26043672",
        "16x16-92d75af37d5417ab",
        "16x16-b1bbdf96bb73bc50",
        "16x16-761df23a65cbd921",
    ),
    "lava_edge": ("64x32-0bb473aaf9822d60",),
    "campfire": (
        "32x32-255b6834161d913a",
        "32x32-36a822e724611f0b",
        "32x32-427d8a57665a46f9",
        "32x32-492d02541dee48af",
        "32x32-92947f56c369d58e",
        "32x32-a7d325bbdbfd6dba",
    ),
    "candle": (
        "15x23-264c7408792313a4",
        "15x23-3f0a8cf2a4ae2c1c",
        "15x23-9ccb26ec347071ad",
        "16x24-7111759c90810434",
        "16x24-90a4fed9cdb0606d",
        "16x24-de5037ca6dff851c",
        "15x23-16843abb018f045b",
        "15x23-884fb2052a5c2c1c",
        "15x23-ee0b021d2015cbed",
    ),
    "candle_row": ("64x32-85531168a23805e2",),
    "candelabrum": (
        "32x40-4e9d132d38eb20c3",
        "32x40-674fba5b6d7dd2d7",
        "32x40-7a7afec071acccdf",
    ),
    "wall_candle": (
        "16x48-2667e1b99904db94",
        "16x48-26a5f95cd30fcabc",
        "16x48-a794fba984ad1676",
        "16x48-cdc8a48a17e79fe8",
    ),
    "wall_torch": (
        "16x48-7045d13debbd32ff",
        "16x48-b0ca1a68e7897a46",
        "16x48-c62cbd5abd025dff",
    ),
    "hearth_pair": (
        "128x32-2bfceb4d7715ad08",
        "128x32-a21a7a667997b6f4",
        "128x32-a76d65d21ee4abef",
    ),
    "hearth_strip": (
        "128x32-824c0e379894ed98",
        "128x32-bba5a24e55ef1ce9",
        "128x32-be7114581dff4306",
    ),
    "crystal": (
        "40x21-d72d06f427af09e7",
        "40x32-33552b8a43ecd917",
        "40x35-7705abf8c23e7682",
    ),
    "burst": (
        "16x8-0471b42228f1bcec",
        "16x8-5224771c816f4c45",
        "16x8-616f330f37d67c35",
        "16x8-9dbdd89b152d2612",
        "16x8-a078ccfbf2313f6e",
        "16x8-a815a5db144d3c21",
        "16x8-b4b6aa09ed08ccf7",
        "16x8-cb97440c1618a51c",
        "16x8-d5fe1fc19626fcb1",
        "24x8-18f67be1ae4fe52a",
        "24x8-58c7f12734e1a8de",
        "24x8-6f10eb6964a2ea0d",
        "24x8-88f0480e6161da80",
        "24x8-bbb695ae4b389031",
        "24x8-e96ade2ddc50de9e",
        "24x8-ecf53a3926ddf116",
        "24x8-f1f4339380a98590",
        "24x8-fc9f7da4aa96c99e",
        "32x8-21b73d50db9ed11c",
        "32x8-9c26c537cfdf0cd7",
        "32x8-acf7d3fdb7158e46",
        "32x8-cf2cc30a6215f5c5",
        "32x8-f5bd3253e5955dd7",
        "32x8-f613a86cdeaecbd2",
        "8x8-83b486d0ddd125c2",
        "8x8-bc9f6a6144343949",
    ),
    "fissure": (
        "32x16-35e257fcd39634e0",
        "32x16-6d9ad955a1b4196c",
        "32x16-88203e3495eb3fe2",
        "32x16-8fe2c04c08d38df6",
        "32x16-935409b66819a02a",
        "32x16-ad419e8752f0c719",
        "32x16-d5b9ea9422c1457c",
        "32x16-dc92fcbfe68ea646",
        "64x32-083348ae3b8c9084",
        "64x32-10d56330a4c54245",
        "64x32-1a2c2166c8498125",
        "64x32-1cc9748ccee446c6",
        "64x32-225ff473ad82131d",
        "64x32-400aa361eddc80e0",
        "64x32-40b21a7271e88eeb",
        "64x32-4e73bff1fe674d53",
        "64x32-62a682901a10c54c",
        "64x32-77bfe5d6112f4e24",
        "64x32-77cce766d34a8032",
        "64x32-7c5b256382f399e5",
        "64x32-7ff5aebc7fb3915e",
        "64x32-813942db45e437a5",
        "64x32-8ee8dcb894c62c12",
        "64x32-8f2efe877b8060a1",
        "64x32-98e6b90b048b4c74",
        "64x32-9c06edbd6dff277b",
        "64x32-9f1c3d20396f80f5",
        "64x32-a02e0d69beb96f46",
        "64x32-a32e9481b02f9128",
        "64x32-a9bc0e3d3d67766b",
        "64x32-c0b6d72b8b1155ae",
        "64x32-cd1cda1751daed12",
        "64x32-ce53d4e8da2b86eb",
        "64x32-d839ee00cd7a3616",
        "64x32-d9b19cf79e90f648",
        "64x32-e124ade0ed89798c",
        "64x32-e368803023ae3d82",
        "64x32-f2f1492351ad2e85",
        "64x32-f5d916e614815fc6",
        "64x32-f5f74973abd90379",
    ),
    "lava_sheet": ("64x32-08dfd226a0e2c559",),
}
KIND = {key: family for family, keys in REVIEWED.items() for key in keys}
DECISIONS = {
    "lava": "Areas 079 and 103 use 16×16 flowing lava. Related variants also occur in areas-050. Follow the orange veins and exclude red crust.",
    "lava_edge": "Only the left 32×32 tile contains lava. The adjacent masonry and steel must remain dark.",
    "lava_sheet": "Full molten surface sheet in terrain-050. Use the same vein ramp as the 16×16 pieces.",
    "fissure": "Area 103 route. Hot red fissures within black volcanic rock. Block the neutral rock, black padding and blue atlas cells.",
    "campfire": "Areas 053, 153 and 192. Six additive campfire sprites on CLUT 0x78cf. Use the bright core, excluding the brown edge and separate log bed.",
    "candle": "Single candle variants in the new field captures. Same x5–9 and y2–7 wick footprint as the original candle set.",
    "candle_row": "Area 046 candle strip. Four independent flames in rows 10–15. Smoke, wax and brass are separate.",
    "candelabrum": "Area 039 dining table. Each of three animation frames has three wicks at different heights.",
    "wall_candle": "Area 027 patterned wall. Only four pixels above the wax emit. The yellow wall illumination is painted into the room.",
    "wall_torch": "Area 079 stone wall. Isolate the red outline and yellow center above the holder. Keep the existing halo dark.",
    "hearth_pair": "Fireplaces, including areas 005 and 039. Only the two upper left 32×16 flame cells, excluding furniture in adjacent cells.",
    "hearth_strip": "Fireplaces, including areas 005 and 039. Four animated flame cells in the upper 16 rows. Do not light the lower atlas.",
    "crystal": "Area 024 Dauna. Three purple additive crystal well overlays. Select bright violet veins only, excluding loose rocks and catwalk.",
    "burst": "Dauna Whelp Breath fragments on page x832, CLUT 0x7e81. Use only yellow and orange cores. Dark red fragments stay unlit.",
}


def _level(kind, x, y, red, green, blue):
    if kind in {"lava", "lava_edge", "lava_sheet"}:
        if (kind == "lava_edge" and x >= 32) or blue > 24 or red < 198:
            return 0
        return min(144, max(0, green - 16))
    if kind == "fissure":
        return min(120, green) if red >= 150 and blue <= 48 else 0
    if kind == "campfire":
        # The fire uses overlapping additive sprites. Dim outer texels can
        # replace brighter layers underneath. Keep only the pale inner flame.
        return 255 if green >= 140 else 0
    if kind == "wall_candle":
        return {(8, 14): 140, (7, 15): 140, (8, 15): 240, (9, 15): 140}.get((x, y), 0)
    if kind == "wall_torch":
        if (x == 10 and y == 16) or (9 <= x <= 11 and 17 <= y <= 19):
            return 225 if x == 10 and y >= 18 else 92
        return 0
    if kind in {"hearth_pair", "hearth_strip"}:
        if y >= 16 or (kind == "hearth_pair" and x >= 64):
            return 0
        return max(0, green - 24)
    if kind == "candle":
        return green if 5 <= x <= 9 and 2 <= y <= 7 else 0
    if kind == "candle_row":
        return green if 5 <= x % 16 <= 9 and 10 <= y <= 15 else 0
    if kind == "candelabrum":
        for start, top in ((4, 10), (13, 5), (22, 3)):
            if start <= x < start + 5 and top <= y < top + 6:
                return green
        return 0
    if kind == "crystal":
        return min(185, max(0, 2 * (green - 56))) if blue > red else 0
    if kind == "burst":
        return green // 2 if green > 41 else 0
    raise ValueError(f"No emission rule for {kind}")


def mask_for(key: str, image: Image.Image) -> Image.Image:
    """Apply a reviewed footprint to the original RGBA image at native size."""
    if key not in KIND:
        raise ValueError(f"Unreviewed light source {key}")
    if image.mode != "RGBA" or image.size != dimensions(key):
        raise ValueError(f"Expected original RGBA image for {key}")
    kind = KIND[key]
    mask = Image.new("L", image.size)
    for y in range(image.height):
        for x in range(image.width):
            red, green, blue, alpha = image.getpixel((x, y))
            if alpha:
                mask.putpixel((x, y), _level(kind, x, y, red, green, blue))
    return mask


def _cell(image, mask, number, kind):
    cell = Image.new("RGB", (256, 97), "#161d23")
    draw = ImageDraw.Draw(cell)
    draw.text((4, 3), f"{number:03d}   {kind}", fill="#eaca96")
    lit = Image.new("RGB", image.size)
    lit.paste(image, mask=mask)
    factor = min(80 / image.width, 72 / image.height)
    size = int(image.width * factor), int(image.height * factor)
    for i, tile in enumerate((image, mask, lit)):
        view = tile.resize(size, Image.Resampling.NEAREST)
        cell.paste(
            view,
            (3 + i * 85 + (80 - size[0]) // 2, 20 + (72 - size[1]) // 2),
            view if not i else None,
        )
    return cell


def export(root: Path, output: Path):
    originals = root / "originals"
    sources = {
        r["id"]: r for r in json.loads((originals / "textures.json").read_text())
    }
    keys = [key for key in KIND if key in sources]
    if not keys:
        raise ValueError("No reviewed light sources in the index")
    folder = output / "edits/brightmaps"
    folder.mkdir(parents=True)
    records = []
    sheet = Image.new("RGB", (4 * 258, ((len(keys) + 3) // 4) * 99), "#0f151a")
    for number, key in enumerate(keys, 1):
        row = sources[key]
        path = originals / row["pack"] / f"{key}.png"
        with Image.open(path) as image:
            mask = mask_for(key, image)
            if not mask.getbbox():
                raise ValueError(f"Empty mask for {key}")
            cell = _cell(image, mask, number, KIND[key])
        sheet.paste(cell, (((number - 1) % 4) * 258, ((number - 1) // 4) * 99))
        target = folder / path.name
        mask.save(target)
        records.append(
            {
                "number": number,
                "key": key,
                "pack": row["pack"],
                "kind": KIND[key],
                "clut": hex(row["clut"]),
                "pixels": sum(mask.histogram()[1:]),
                "peak": mask.getextrema()[1],
                "bounds": mask.getbbox(),
                "evidence": DECISIONS[KIND[key]],
                "source_sha256": row["source_sha256"],
                "sha256": hashlib.sha256(target.read_bytes()).hexdigest(),
            }
        )
    sheet.save(output / "contact.png")
    (output / "index.json").write_text(json.dumps(records, indent=2) + "\n")
    return records


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    print(len(export(args.root, args.output)), "reviewed masks")


if __name__ == "__main__":
    main()
