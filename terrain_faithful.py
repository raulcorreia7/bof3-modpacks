"""Export USA map terrain to embedded glTF and derive Enhanced terrain texture keys."""

import argparse
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image


def read_area(directory):
    entries = json.loads((directory / "emi.json").read_text())["entries"]
    files = {e["ram_ptr"]: directory / e["name"] for e in entries}
    raw = np.fromfile(files[0x0A081000], dtype=np.uint8)
    # 16 columns of 32-word by 32-line uploads. Each word stores two 8-bit indices.
    sheet = raw.reshape(8, 16, 32, 64).transpose(0, 2, 1, 3).reshape(256, 1024)
    colors = np.fromfile(files[0x80033E00], dtype="<u2").reshape(-1, 256)
    for entry in entries:
        path = directory / entry["name"]
        header = path.read_bytes()[:48]
        if len(header) < 48:
            continue
        count = header[0] * header[1]
        if (
            count
            and int.from_bytes(header[20:22], "little") == 12 + count
            and int.from_bytes(header[2:4], "little") == 12 + count + (count + 3) // 4
        ):
            return path, sheet, colors
    raise ValueError(f"No map bundle in {directory}")


def rgba(words):
    rgb = (words[:, :, None] >> np.array([0, 5, 10], dtype=np.uint16)) & 31
    return np.dstack(((rgb << 3) | (rgb >> 2), (words >> 15) * 255)).astype(np.uint8)


def capture(directory, pixels, x, row):
    raw = pixels.tobytes()
    digest = 14695981039346656037
    for byte in raw:
        digest = ((digest ^ byte) * 1099511628211) & 0xFFFFFFFFFFFFFFFF
    height, width = pixels.shape[:2]
    key = f"{width}x{height}-{digest:016x}"
    info = {
        "id": key,
        "width": width,
        "height": height,
        "page_x": x,
        "page_y": 256,
        "clut": row * 64,
        "bpp": 1,
    }
    (directory / f"{key}.bin").write_bytes(raw)
    (directory / f"{key}.json").write_text(json.dumps(info))
    return key


def layer(directory, sheet, colors, page, clut, rects):
    x, y = page
    cx, row = clut
    assert y == 256 and cx == 0 and 483 <= row < 483 + len(colors)
    offset = (x - 320) * 2
    indices = sheet[:, offset : offset + 256]
    assert indices.shape == (256, 256)
    pixels = rgba(colors[row - 483][indices])
    mask = np.zeros((256, 256), dtype=bool)
    tiles = set()
    for u, v, r, b in rects:
        mask[v:b, u:r] = True
        if r - u == 16 and b - v == 16:
            tiles.add((u, v, 16, 16))
        if u // 64 == (r - 1) // 64 and v // 32 == (b - 1) // 32:
            tiles.add((u // 64 * 64, v // 32 * 32, 64, 32))
    keys = {
        capture(directory, pixels[v : v + h, u : u + w], x, row)
        for u, v, w, h in sorted(tiles)
    }
    pixels[~mask] = 0
    pixels[:, :, 3] = np.any(pixels, axis=2) * 255
    return pixels, keys


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("disc", "remaster", "helper", "output"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    sys.path.insert(0, str(args.remaster.resolve() / "src"))
    from bof3_remaster.glb import build_drawable_terrain_glb
    from bof3_remaster.tools.bridge import run_field_quads

    root = args.output
    root.mkdir(parents=True)
    records = []
    for directory in sorted((args.disc / "BIN").glob("WORLD*/AREA[0-9][0-9][0-9]")):
        name = directory.name.lower()
        bundle, sheet, colors = read_area(directory)
        quads = run_field_quads([bundle], field_bin=args.helper)[0]
        groups = {}
        for q in quads:
            assert q.depth == 8
            if q.shade:
                groups.setdefault((q.page, q.clut), set()).add(q.uv_rect())
        output = root / name
        output.mkdir()
        captures = root / f"terrain-{name[4:6]}0"
        captures.mkdir(exist_ok=True)
        layers = {}
        keys = set()
        for (page, clut), rects in groups.items():
            pixels, ids = layer(captures, sheet, colors, page, clut, rects)
            keys.update(ids)
            image = output / f"page-{page[0]}-clut-{clut[1]}.png"
            Image.fromarray(pixels).save(image)
            layers[page, clut] = image
        if quads:
            build_drawable_terrain_glb(output / f"{name}.glb", name, quads, layers)
        records.append(
            {
                "area": name,
                "quads": len(quads),
                "layers": len(layers),
                "keys": sorted(keys),
            }
        )
        print(name, len(quads), len(layers), len(keys), flush=True)
    (root / "maps.json").write_text(json.dumps(records, indent=2))


if __name__ == "__main__":
    main()
