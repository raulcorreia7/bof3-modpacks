"""Prepare 4x texture inputs and build a selectable Enhanced texture mod.

`prepare` turns `--dump-textures` captures into 1x RGB PNGs for ComfyUI and a
selection manifest. `build` packs the 4x outputs into a selectable `.pk4` with
`mod.toml`, `profile.toml`, `media/render/*.png` and a human-readable manifest.
"""

from __future__ import annotations

import argparse
import json
import struct
import sys
import zlib
from collections import deque
from pathlib import Path

from pack_writer import write_pack

PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"
MAX_PACK_BYTES = 64 * 1024 * 1024

PROFILE = """schema_version = 2

[display.resolution]
internal_res = 2
aspect = "display"
widescreen = "auto"

[display.rendering]
aa = "off"
texture_filter = "nearest"
texture_scale = "4x"
texture_policy = "all"
precise_geometry = true

[display.filters]
post_aa = "off"
output_filter = "bicubic"
display_effect = "off"

[display.color]
color_24bit = true
dither = "deband"
chroma_smooth = true
"""


def chunk(kind: bytes, data: bytes) -> bytes:
    return (
        struct.pack(">I", len(data))
        + kind
        + data
        + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)
    )


def write_rgb_png(path: Path, width: int, height: int, pixels: bytes) -> None:
    stride = width * 3
    raw = bytearray()
    for y in range(height):
        raw.append(0)
        raw.extend(pixels[y * stride : (y + 1) * stride])
    path.write_bytes(
        PNG_SIGNATURE
        + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(bytes(raw), 9))
        + chunk(b"IEND", b"")
    )


def png_size(path: Path) -> tuple[int, int]:
    data = path.read_bytes()
    if len(data) < 24 or data[:8] != PNG_SIGNATURE or data[12:16] != b"IHDR":
        raise ValueError(f"{path}: not a PNG")
    width, height = struct.unpack(">II", data[16:24])
    return int(width), int(height)


def read_capture(path: Path) -> tuple[int, int, bytes]:
    width, height = (int(value) for value in path.stem.split("-")[0].split("x"))
    data = path.read_bytes()
    if len(data) != width * height * 4:
        raise ValueError(
            f"{path}: expected {width}x{height} RGBA, got {len(data)} bytes"
        )
    return width, height, data


def padded_rgb(path: Path) -> tuple[int, int, bytes]:
    width, height, data = read_capture(path)
    pixels = [data[i : i + 4] for i in range(0, len(data), 4)]
    rgb = bytearray(width * height * 3)
    covered = [any(pixel) for pixel in pixels]
    colors: list[bytes | None] = [None] * (width * height)
    queue: deque[int] = deque()
    for i, pixel in enumerate(pixels):
        if covered[i]:
            colors[i] = pixel[:3]
            queue.append(i)
    if not queue:
        return width, height, bytes(rgb)
    while queue:
        index = queue.popleft()
        x, y = index % width, index // width
        for nx, ny in ((x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)):
            if 0 <= nx < width and 0 <= ny < height:
                ni = ny * width + nx
                if colors[ni] is None:
                    colors[ni] = colors[index]
                    queue.append(ni)
    for i, color in enumerate(colors):
        rgb[i * 3 : i * 3 + 3] = color if color is not None else b"\0\0\0"
    return width, height, bytes(rgb)


def load_records(captures: Path, id_list: list[str] | None) -> list[dict]:
    names = (
        sorted(id_list)
        if id_list is not None
        else sorted(p.stem for p in captures.glob("*.bin"))
    )
    records = []
    for name in names:
        binary = captures / f"{name}.bin"
        if not binary.is_file():
            raise ValueError(f"missing capture {binary}")
        width, height, _ = read_capture(binary)
        meta = captures / f"{name}.json"
        record = {"id": name, "width": width, "height": height}
        if meta.is_file():
            record.update(json.loads(meta.read_text(encoding="utf-8")))
            if (record["width"], record["height"]) != (width, height):
                raise ValueError(f"{meta}: dimensions do not match the capture")
        records.append(record)
    return records


def prepare(args: argparse.Namespace) -> int:
    id_list = (
        Path(args.id_list).read_text(encoding="utf-8").split() if args.id_list else None
    )
    records = load_records(args.captures, id_list)
    if not records:
        raise ValueError("no captures selected")
    args.output.mkdir(parents=True, exist_ok=True)
    for record in records:
        width, height, rgb = padded_rgb(args.captures / f"{record['id']}.bin")
        write_rgb_png(args.output / f"{record['id']}.png", width, height, rgb)
    (args.output / "selection.json").write_text(
        json.dumps(records, indent=2) + "\n", encoding="utf-8"
    )
    print(f"Prepared {len(records)} inputs in {args.output}")
    return 0


def build(args: argparse.Namespace) -> int:
    if args.selection:
        records = json.loads(args.selection.read_text(encoding="utf-8"))
    else:
        id_list = (
            Path(args.id_list).read_text(encoding="utf-8").split()
            if args.id_list
            else None
        )
        records = load_records(args.captures, id_list)
    if not records:
        raise ValueError("no captures selected")
    profile = args.profile.read_text(encoding="utf-8") if args.profile else PROFILE
    manifest = (
        "api_version = 1\n"
        f'id = "{args.mod_id}"\n'
        f'name = "{args.name}"\n'
        f'description = "{args.description}"\n'
        'profile = "profile.toml"\n'
        "textures = true\n"
    )
    lines = ["# Capture metadata. Runtime keys live in media/render/."]
    entries: dict[str, bytes] = {
        "mod.toml": manifest.encode(),
        "profile.toml": profile.encode(),
    }
    for record in records:
        source = args.upscaled / f"{record['id']}.png"
        if not source.is_file():
            raise ValueError(f"missing upscaled image {source}")
        sw, sh = png_size(source)
        if (sw, sh) != (record["width"] * 4, record["height"] * 4):
            raise ValueError(
                f"{source}: expected {record['width'] * 4}x{record['height'] * 4}, got {sw}x{sh}"
            )
        data = source.read_bytes()
        entries[f"media/render/{record['id']}.png"] = data
        lines.append(
            f"[[textures]]\n"
            f'id = "{record["id"]}"\n'
            f"width = {record['width']}\n"
            f"height = {record['height']}\n"
            f"page_x = {record.get('page_x', 0)}\n"
            f"page_y = {record.get('page_y', 0)}\n"
            f"bpp = {record.get('bpp', 0)}\n"
            f"clut = {record.get('clut', 0)}\n"
        )
    entries["textures.toml"] = ("\n".join(lines) + "\n").encode()
    args.output.parent.mkdir(parents=True, exist_ok=True)
    write_pack(args.output, entries)
    size = args.output.stat().st_size
    if size > MAX_PACK_BYTES:
        args.output.unlink()
        raise ValueError(f"pack is {size} bytes, above the 64 MiB selectable-mod limit")
    print(f"Built {args.output} ({len(records)} textures, {size} bytes)")
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    p = sub.add_parser("prepare", help="Write padded 1x RGB PNGs and selection.json.")
    p.add_argument("captures", type=Path)
    p.add_argument("output", type=Path)
    p.add_argument("--id-list")
    p.set_defaults(func=prepare)
    b = sub.add_parser("build", help="Pack 4x PNGs into a selectable Enhanced mod.")
    b.add_argument("captures", type=Path)
    b.add_argument("upscaled", type=Path)
    b.add_argument("output", type=Path)
    b.add_argument("--selection", type=Path)
    b.add_argument("--id-list")
    b.add_argument("--profile", type=Path)
    b.add_argument("--mod-id", default="ui-fonts-upscale")
    b.add_argument("--name", default="UI and Fonts Upscale")
    b.add_argument(
        "--description",
        default="4x bicubic UI and font textures. Enables 4x texture scaling.",
    )
    b.set_defaults(func=build)
    args = parser.parse_args(argv)
    try:
        return args.func(args)
    except (OSError, ValueError) as error:
        print(f"error: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
