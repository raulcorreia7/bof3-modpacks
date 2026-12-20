"""Audit Enhanced archives, offline PNG previews and sprite playback metadata."""

import argparse
import hashlib
import json
import re
import struct
import tomllib
import zipfile
import zlib
from pathlib import Path

from .styles import EDITIONS, edition_root


def check(valid, item):
    if not valid:
        raise ValueError(f"Verification failed for {item}")


def png_size(data, name):
    check(data.startswith(b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR"), name)
    offset = 8
    while offset < len(data):
        size, kind = struct.unpack_from(">I4s", data, offset)
        end = offset + 8 + size
        check(end + 4 <= len(data), name)
        checksum = struct.unpack_from(">I", data, end)[0]
        check(zlib.crc32(data[offset + 4 : end]) == checksum, name)
        offset = end + 4
        if kind == b"IEND":
            check(offset == len(data), name)
            return struct.unpack_from(">II", data, 16)
    raise ValueError(f"Truncated PNG {name}")


def verify_pack(path, row):
    check(path.stat().st_size == row["bytes"], path)
    check(hashlib.sha256(path.read_bytes()).hexdigest() == row["sha256"], path)
    keys = row["textures"]
    expected = ["mod.toml", *[f"media/render/{key}.png" for key in keys]]
    if not keys:
        expected.append("profile.toml")
    with zipfile.ZipFile(path) as archive:
        check(sorted(archive.namelist()) == sorted(expected), path)
        manifest = tomllib.loads(archive.read("mod.toml").decode())
        check(manifest["id"] == path.stem and manifest["api_version"] == 1, path)
        if not keys:
            check(manifest["profile"] == "profile.toml", path)
            display = tomllib.loads(archive.read("profile.toml").decode())["display"]
            check(display["rendering"]["texture_scale"] == "4x", path)
            check(display["rendering"]["texture_policy"] == "all", path)
            return
        check(manifest["textures"] is True, path)
        for key in keys:
            check(re.fullmatch(r"[1-9]\d{0,3}x[1-9]\d{0,3}-[0-9a-f]{16}", key), key)
            size = tuple(int(n) * 4 for n in key.split("-")[0].split("x"))
            check(png_size(archive.read(f"media/render/{key}.png"), key) == size, key)


def verify_textures(root, edition):
    base = edition_root(root, edition)
    packs = base / "packs"
    catalog = json.loads((packs / "catalog.json").read_text())
    check(catalog["scale"] == 4 and catalog["version"] == 1, packs)
    rows = catalog["packs"]
    check(
        sorted(r["file"] for r in rows) == sorted(p.name for p in packs.glob("*.pk4")),
        packs,
    )
    checksums = (packs / "SHA256SUMS.txt").read_text().splitlines()
    check(checksums == [f"{r['sha256']}  {r['file']}" for r in rows], packs)
    owners = {}
    for row in rows:
        path = packs / row["file"]
        verify_pack(path, row)
        for key in row["textures"]:
            check(key not in owners, key)
            owners[key] = path.stem
    originals = json.loads((root / "originals/textures.json").read_text())
    check(len(originals) == len(owners) > 0, "texture counts")
    for record in originals:
        key = record["id"]
        pack = owners.pop(key)
        check(pack == record["pack"].replace("faithful-", edition + "-", 1), key)
        w, h = record["width"], record["height"]
        check(key.startswith(f"{w}x{h}-"), key)
        for folder, factor in (
            (root / "originals" / record["pack"], 1),
            (base / "upscaled" / pack, 4),
        ):
            path = folder / f"{key}.png"
            check(png_size(path.read_bytes(), path) == (w * factor, h * factor), path)
    print(
        f"{edition} {len(rows)} archives, {len(originals)} unique render keys and preview pairs verified"
    )


def verify_sheet(folder, sheet, source):
    meta = json.loads(Path(source["json"]).read_text())
    output = json.loads((folder / "frames.json").read_text())
    check(output["id"] == source["id"] and output["scale"] == 4, folder)
    check(output["tags"] == meta["meta"]["frameTags"], folder)
    check(len(output["frames"]) == sheet["count"] == source["frame_count"], folder)
    files = {}
    for frame, original in zip(output["frames"], meta["frames"], strict=True):
        name = frame["file"]
        check(re.fullmatch(r"\d{4,}\.png", name), folder)
        path = folder / name
        check(
            frame["duration"] == original["duration"]
            and frame["name"] == original["filename"],
            path,
        )
        if name not in files:
            files[name] = png_size(path.read_bytes(), path)
        for axis, dimension in enumerate(("w", "h")):
            limit = original["sourceSize"][dimension] * 4
            offset = frame["offset"][axis]
            check(
                frame["size"][axis] == limit
                and 0 <= offset <= limit - files[name][axis],
                path,
            )
    check(len(files) == sheet["unique"], folder)


def verify_sprites(root):
    prepared = json.loads((root / "work/t2-prepared/prepared.json").read_text())
    sources = {s["id"]: s for s in prepared["sprites"]}
    sheets = json.loads((root / "frames/index.json").read_text())
    check(len(sheets) == len(sources) == len(prepared["sprites"]) > 0, "sprite counts")
    for sheet in sheets:
        source = sources.pop(sheet["id"])
        check(sheet["folder"] == f"{source['bank']}-s{source['section']}", sheet["id"])
        verify_sheet(root / "frames" / sheet["folder"], sheet, source)
    print(
        f"{len(sheets)} sheets, {sum(s['count'] for s in sheets)} timings and {sum(s['unique'] for s in sheets)} sprite files verified"
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    root = parser.parse_args().root
    for edition in EDITIONS:
        if edition == "faithful" or edition_root(root, edition).exists():
            verify_textures(root, edition)
    verify_sprites(root)


if __name__ == "__main__":
    main()
