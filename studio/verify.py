"""Audit Enhanced archives, offline PNG previews and sprite playback metadata."""

import argparse
import hashlib
import json
import re
import struct
import tomllib
import zipfile
import zlib
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from contextlib import nullcontext
from functools import partial
from io import BytesIO
from pathlib import Path

from pack_writer import iter_packs
from texture_pack import MAX_PACK_BYTES

from .build import PROFILES, profile
from .sources import load_prepared
from .styles import EDITIONS, edition_root

KEY = re.compile(r"[1-9]\d{0,3}x[1-9]\d{0,3}-[0-9a-f]{16}")
_PLAIN_PNG = {b"\x08\x02\x00\x00\x00": "RGB", b"\x08\x06\x00\x00\x00": "RGBA"}


def check(valid, item):
    if not valid:
        raise ValueError(f"Verification failed for {item}")


def check_mask_rows(compressed, size, name):
    width, height = size
    stride = width + 1
    decoder = zlib.decompressobj()
    try:
        rows = decoder.decompress(compressed, stride * height + 1)
    except zlib.error as exc:
        raise ValueError(f"Corrupt mask {name}") from exc
    check(
        decoder.eof and not decoder.unused_data and len(rows) == stride * height, name
    )
    check(all(f <= 4 for f in rows[::stride]), name)


def _inspect_png(data, name, *, mask_size=None):
    check(data.startswith(b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR"), name)
    if mask_size:
        # Masks carry a single 8-bit channel, with no alpha or animation.
        compressed = bytearray()
        check(data[24:29] == b"\x08\x00\x00\x00\x00", name)
    stream = None
    chunks = 0
    offset = 8
    while offset < len(data):
        chunks += 1
        check(offset + 12 <= len(data), name)
        size, kind = struct.unpack_from(">I4s", data, offset)
        end = offset + 8 + size
        check(end + 4 <= len(data), name)
        checksum = struct.unpack_from(">I", data, end)[0]
        check(zlib.crc32(data[offset + 4 : end]) == checksum, name)
        offset = end + 4
        if mask_size:
            check(kind not in (b"tRNS", b"acTL"), name)
            if kind == b"IDAT":
                compressed.extend(data[end - size : end])
        if kind == b"IDAT" and size:
            stream = slice(end - size, end)
        if kind == b"IEND":
            check(stream is not None and not size and offset == len(data), name)
            dimensions = struct.unpack_from(">II", data, 16)
            if mask_size:
                check(dimensions == mask_size, name)
                check_mask_rows(compressed, mask_size, name)
            return dimensions, stream if chunks == 3 else None
    raise ValueError(f"Truncated PNG {name}")


def png_size(data, name, *, mask_size=None):
    size, _ = _inspect_png(data, name, mask_size=mask_size)
    return size


def _decode(data, name, expected):
    from PIL import Image

    size, stream = _inspect_png(data, name)
    check(size == expected, name)
    mode = _PLAIN_PNG.get(data[24:29])
    limit = Image.MAX_IMAGE_PIXELS
    if stream and mode and (limit is None or size[0] * size[1] <= limit):
        # A plain IHDR/IDAT/IEND export is already parsed and CRC-checked.
        # Pillow's native PNG decoder can consume the single IDAT directly.
        return Image.frombytes(mode, size, memoryview(data)[stream], "zip", mode)
    return Image.open(BytesIO(data), formats=["PNG"])


def _rgb(image, name):
    check(
        not getattr(image, "is_animated", False) and image.mode in ("RGB", "RGBA"), name
    )
    return image if image.mode == "RGB" else image.convert("RGB")


def check_pixels(
    archive, key, packed, local, preview, source, size, *, coverage=None, seen=None
):
    from PIL import Image

    from .preview import preview_alpha

    original = source.read_bytes()
    native = (size[0] // 4, size[1] // 4)
    if coverage is None:
        coverage = f"media/coverage/{key}.png" in archive.namelist()
    if coverage:
        check(png_size(original, source) == native, source)
        alpha = preview_alpha(archive, key, source, size)
    else:
        # STP variants can share pixel data. Compare all three byte strings
        # and dimensions before reusing a result, even for hardlinked files.
        if seen is not None and len(packed) + len(local) + len(original) <= 16 * 1024:
            record = (size, packed, local, original)
            if record in seen:
                return
            seen.add(record)
        with _decode(original, source, native) as image:
            rgba = image if image.mode == "RGBA" else image.convert("RGBA")
            alpha = rgba.getchannel("A").resize(size, Image.Resampling.NEAREST)
    with _decode(local, preview, size) as image:
        color = _rgb(image, preview)
        if packed != local:
            with _decode(packed, key, size) as render:
                check(
                    _rgb(render, key).tobytes() == color.tobytes(),
                    f"preview RGB {preview}",
                )
        if image.mode == "RGB":
            image.load()
            equal = "transparency" not in image.info and alpha.getextrema() == (
                255,
                255,
            )
        else:
            equal = image.getchannel("A").tobytes() == alpha.tobytes()
        check(equal, f"preview alpha {preview}")


def verify_pack(
    path,
    row,
    *,
    coverage_dir=None,
    brightmaps_dir=None,
    preview_dir=None,
    original_dir=None,
    expected_masks=None,
):
    check(path.stat().st_size == row["bytes"], path)
    content = path.read_bytes()
    check(hashlib.sha256(content).hexdigest() == row["sha256"], path)
    keys = row["textures"]
    expected = ["mod.toml", *[f"media/render/{key}.png" for key in keys]]
    if not keys:
        expected.append("profile.toml")
    with zipfile.ZipFile(BytesIO(content)) as archive:
        members = archive.infolist()
        check(
            len(members) <= 1024
            and sum(m.file_size for m in members) <= MAX_PACK_BYTES,
            path,
        )
        names = archive.namelist()
        masks = {
            f"media/{layer}/{key}.png"
            for key in keys
            for layer in ("brightmaps", "coverage")
        }.intersection(names)
        if expected_masks is not None:
            check(masks == expected_masks, sorted(masks ^ expected_masks))
        check(sorted(names) == sorted([*expected, *masks]), path)
        manifest = tomllib.loads(archive.read("mod.toml").decode())
        version = manifest.get("schema", manifest.get("api_version"))
        check(
            manifest["id"] == path.stem and type(version) is int and version == 1, path
        )
        if not keys:
            check(manifest["profile"] == "profile.toml", path)
            settings = tomllib.loads(archive.read("profile.toml").decode())
            display = settings["display"]
            check(display["rendering"]["texture_scale"] == "4x", path)
            check(display["rendering"]["texture_policy"] == "all", path)
            return settings
        check(manifest["textures"] is True, path)
        # CRC frequency only bounds the cache. It never proves equality.
        counts = Counter(m.CRC for m in members) if original_dir is not None else {}
        seen = set()
        for key in keys:
            check(KEY.fullmatch(key), key)
            native = tuple(map(int, key.split("-")[0].split("x")))
            size = tuple(n * 4 for n in native)
            for layer, mask_size, folder in (
                ("brightmaps", native, brightmaps_dir),
                ("coverage", size, coverage_dir),
            ):
                mask = f"media/{layer}/{key}.png"
                if mask in masks:
                    payload = archive.read(mask)
                    png_size(payload, mask, mask_size=mask_size)
                    if folder is not None:
                        local = folder / f"{key}.png"
                        check(local.is_file() and local.read_bytes() == payload, local)
                elif folder is not None and expected_masks is None:
                    check(not (folder / f"{key}.png").exists(), mask)
            member = archive.getinfo(f"media/render/{key}.png")
            packed = archive.read(member)
            if preview_dir is None:
                check(png_size(packed, key) == size, key)
                continue
            preview = preview_dir / f"{key}.png"
            local = preview.read_bytes()
            if original_dir is None:
                check(png_size(packed, key) == size, key)
                if packed != local:
                    check(png_size(local, preview) == size, preview)
                continue
            check_pixels(
                archive,
                key,
                packed,
                local,
                preview,
                original_dir / f"{key}.png",
                size,
                coverage=f"media/coverage/{key}.png" in masks,
                seen=seen if counts[member.CRC] > 1 else None,
            )


def expected_profiles(edition):
    settings = {}
    for name, quality in PROFILES.items():
        doc = tomllib.loads(profile(quality).decode())
        if edition != "faithful":
            doc["display"]["rendering"].update(
                precise_geometry=True, motion_interpolation="standard"
            )
        settings[f"{edition}-{name}"] = doc
    return settings


def _original_index(root, *, complete, pixels):
    folder = root / "originals"
    originals = json.loads((folder / "textures.json").read_text())
    records = {}
    for row in originals:
        key, pack = row["id"], row["pack"]
        check(KEY.fullmatch(key), key)
        check(key not in records and re.fullmatch("faithful-[a-z0-9-]+", pack), key)
        size = row["width"], row["height"]
        check(all(type(n) is int for n in size), key)
        check(key.startswith(f"{size[0]}x{size[1]}-"), key)
        # A full pixel audit validates the native PNG while comparing its alpha.
        if not pixels:
            path = folder / pack / f"{key}.png"
            check(png_size(path.read_bytes(), path) == size, path)
        records[key] = row
    check(records, "empty originals")
    if complete:
        check(sum(1 for _ in folder.rglob("*.png")) == len(records), folder)
    return records


def verify_originals(root, *, complete):
    return _original_index(root, complete=complete, pixels=False)


def installed_pack(row, expected_masks=None, *, base, source):
    path = base / "packs" / row["file"]
    native = path.stem.replace(base.name + "-", "faithful-", 1)
    return verify_pack(
        path,
        row,
        coverage_dir=base / "coverage",
        brightmaps_dir=base / "brightmaps",
        preview_dir=base / "upscaled" / path.stem,
        original_dir=source / native if source else None,
        expected_masks=expected_masks,
    )


def verify_textures(
    root, edition, *, originals=None, complete=False, pixels=False, pool=None
):
    if originals is None:
        originals = _original_index(root, complete=complete, pixels=pixels)
    base = edition_root(root, edition)
    packs = base / "packs"
    catalog = json.loads((packs / "catalog.json").read_text())
    check(catalog["scale"] == 4 and catalog["version"] == 1, packs)
    rows = catalog["packs"]
    check(
        sorted(r["file"] for r in rows) == sorted(p.name for p in iter_packs(packs)),
        packs,
    )
    checksums = (packs / "SHA256SUMS.txt").read_text().splitlines()
    check(checksums == [f"{r['sha256']}  {r['file']}" for r in rows], packs)
    local_masks = defaultdict(set)
    for layer in ("coverage", "brightmaps"):
        folder = base / layer
        for mask in folder.rglob("*.png"):
            check(mask.parent == folder and mask.stem in originals, mask)
            owner = originals[mask.stem]["pack"].replace("faithful-", edition + "-", 1)
            local_masks[owner].add(f"media/{layer}/{mask.name}")
    remaining = set(originals)
    profiles = {}
    for row in rows:
        path = packs / row["file"]
        check(path.stem.startswith(edition + "-"), path)
        for key in row["textures"]:
            check(key in remaining, f"duplicate or unknown texture {key} in {path}")
            remaining.remove(key)
            source = originals[key]
            check(
                path.stem == source["pack"].replace("faithful-", edition + "-", 1), key
            )
    check(not remaining, f"{edition} missing {len(remaining)} textures")
    verify = partial(
        installed_pack, base=base, source=root / "originals" if pixels else None
    )
    schedule = map if pool is None else pool.map
    results = schedule(
        verify, rows, (local_masks[Path(row["file"]).stem] for row in rows)
    )
    for row, settings in zip(rows, results, strict=True):
        if settings is not None:
            profiles[Path(row["file"]).stem] = settings
    if complete:
        check(profiles == expected_profiles(edition), f"{edition} display profiles")
        check(
            sum(1 for _ in (base / "upscaled").rglob("*.png")) == len(originals),
            base / "upscaled",
        )
    print(
        f"{edition} {len(rows)} archives, {len(originals)} unique render keys and preview pairs verified"
        + (" including RGB and alpha" if pixels else ""),
        flush=True,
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
    prepared = load_prepared(root / "work/t2-prepared", "sprites")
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


def verify_sprite_editions(root, *, complete=False, pixels=False, jobs=1):
    """Audit the alternate animation previews independently of their source frames."""
    from .actors import sprite_aliases, sprites

    parent = root / "sprite-editions"
    expected = set(EDITIONS) - {"bicubic"}
    found = (
        {p.name for p in parent.iterdir() if p.is_dir()} if parent.exists() else set()
    )
    if complete:
        check(
            found == expected,
            f"missing or unexpected sprite editions {sorted(expected ^ found)}",
        )
    if not found.intersection(expected):
        return
    crops = sprites.collect(root, jobs)
    for edition in sorted(found.intersection(expected)):
        folder = parent / edition
        check(
            sprites.stored_recipe(folder) == sprites.recipe(edition),
            f"stale {edition} sprite recipe",
        )
        manifest = sprites.manifest_for(edition, crops)
        if complete:
            files = {path for crop in crops.values() for path in crop.paths}
            check(
                files == {p.relative_to(folder) for p in folder.glob("*/*.png")},
                f"{edition} sprite files",
            )
        report = sprite_aliases.audit(
            folder,
            crops,
            manifest,
            coverage=partial(sprites.coverage, edition=edition) if pixels else None,
        )
        print(
            f"{edition} · {report.files:,} sprite previews, {report.linked:,} shared and {report.variants:,} distinct variants verified",
            flush=True,
        )


def verify_map_previews(root):
    """Check all four generated versions against the prepared model and its pages."""
    from .artwork.surface import view
    from .materials import read_map, validate_bindings

    mesh_dir = root / "work/t2-prepared/meshes"
    sources = {}
    for path in mesh_dir.glob("world*_area[0-9][0-9][0-9].glb"):
        area = path.stem.rsplit("_", 1)[1]
        check(area not in sources, f"ambiguous map {area}")
        sources[area] = path
    rows = json.loads((root / "maps/index.json").read_bytes())
    indexed = {row["area"] for row in rows}
    check(indexed == sources.keys() and len(rows) == len(indexed) > 0, "map inventory")

    for row in rows:
        area = row["area"]
        native, original = read_map(sources[area])
        info = native["asset"]["extras"]["bof3"]
        size = info["geometry_bytes"]
        check(
            0 < size <= len(original) - 8 and row["quads"] == info["quad_count"], area
        )
        folder = root / "maps" / area
        glb = f"{area}.glb"
        model, payload = read_map(folder / glb)
        check(model["asset"]["extras"]["bof3"]["texture_scale"] == 4, area)
        check(payload[8 : 8 + size] == original[8 : 8 + size], f"{area} geometry")
        check(
            row["layers"] == len(model["images"]) == len(native["images"]),
            f"{area} layers",
        )
        for image in model["images"]:
            binding = image["extras"]["bof3"]
            path = folder / f"page-{binding['page'][0]}-clut-{binding['clut'][1]}.png"
            check(view(model, payload, image["bufferView"]) == path.read_bytes(), path)

        for variant in ("maps", "materials", "relief"):
            file = root / variant / glb
            doc, data = (model, payload) if variant == "maps" else read_map(file)
            validate_bindings(doc)
            check(data[8:].startswith(payload[8:]), f"{area} {variant} payload")
            for key in ("accessors", "meshes", "nodes", "scenes"):
                check(doc.get(key) == native.get(key), f"{area} {variant} {key}")
            check(
                doc["images"][: row["layers"]] == native["images"],
                f"{area} {variant} pages",
            )
            check(
                doc["bufferViews"][: len(model["bufferViews"])] == model["bufferViews"],
                f"{area} {variant} buffer views",
            )
    print(f"{len(rows)} maps verified across Legacy, 4×, PBR and Relief")


def verify_editions(root, *, complete=False, pixels=False, jobs=1):
    check(jobs >= 1, "positive job count")
    if complete:
        found = {p.name for p in (root / "editions").iterdir() if p.is_dir()}
        check(
            found == set(EDITIONS),
            f"missing or unexpected editions {sorted(found ^ set(EDITIONS))}",
        )
    originals = _original_index(root, complete=complete, pixels=pixels)
    with ProcessPoolExecutor(max_workers=jobs) if jobs > 1 else nullcontext() as pool:
        for edition in EDITIONS:
            if edition == "faithful" or edition_root(root, edition).exists():
                verify_textures(
                    root,
                    edition,
                    originals=originals,
                    complete=complete,
                    pixels=pixels,
                    pool=pool,
                )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument(
        "--complete",
        action="store_true",
        help="Require all editions, profiles, map variants and exact sprite preview counts.",
    )
    parser.add_argument(
        "--pixels",
        action="store_true",
        help="Decode previews and compare RGB with archive renders and alpha with coverage or native transparency (requires Pillow).",
    )
    parser.add_argument(
        "--jobs", type=int, default=1, help="Concurrent archive checks (default 1)."
    )
    args = parser.parse_args()
    if args.jobs < 1:
        parser.error("--jobs must be positive")
    if args.complete:
        verify_map_previews(args.root)
    verify_editions(
        args.root, complete=args.complete, pixels=args.pixels, jobs=args.jobs
    )
    verify_sprites(args.root)
    verify_sprite_editions(
        args.root, complete=args.complete, pixels=args.pixels, jobs=args.jobs
    )


if __name__ == "__main__":
    main()
