"""Extract and cook indexed PNG edits for the Enhanced texture loader."""

import argparse
import base64
import hashlib
import json
import re
import shutil
import tempfile
import zipfile
from io import BytesIO
from pathlib import Path

from PIL import Image

from faithful import catalog
from pack_writer import iter_packs, write_pack

from .sources import dimensions, load_sources
from .styles import EDITIONS, edition_root
from .verify import KEY

_COVERAGE = bytes([0] + [255] * 255)
MAX_PNG = 16 * 1024**2
LAYERS = ("render", "brightmaps", "coverage")


def pack_files(packs):
    files = iter_packs(packs)
    prefixes = {p.stem.split("-")[0] for p in files}
    if len(prefixes) != 1 or not prefixes.issubset(EDITIONS):
        raise ValueError("Choose one edition folder")
    return files


def index_packs(packs):
    index = {}
    for pack in pack_files(packs):
        with zipfile.ZipFile(pack) as archive:
            for entry in archive.infolist():
                name = entry.filename
                if not name.startswith("media/render/"):
                    continue
                key = name.rsplit("/", 1)[-1].rsplit(".", 1)[0]
                if not key.isascii() or not KEY.fullmatch(key):
                    raise ValueError(f"Invalid render key {key}")
                if key in index:
                    raise ValueError(f"Duplicate key {key}")
                index[key] = pack
    if not index:
        raise ValueError("No replacement PNGs found")
    return index


def _original_png(size, data, cache):
    # Bit 31 controls blending. Only an all-zero word is transparent.
    rgba = bytearray(data)
    rgba[3::4] = bytes(map(bool, memoryview(data).cast("I"))).translate(_COVERAGE)
    pixels = bytes(rgba)
    key = size, pixels
    if key in cache:
        return cache[key]
    stream = BytesIO()
    Image.frombytes("RGBA", size, pixels).save(stream, format="PNG", compress_level=2)
    png = stream.getvalue()
    if len(pixels) <= 8192:
        cache[key] = png
    return png


def extract(packs, sources, output):
    output.mkdir(parents=True)
    records = []
    owner = None
    for key, pack in index_packs(packs).items():
        if pack != owner:
            owner = pack
            directory = output / pack.stem
            directory.mkdir(exist_ok=True)
            # STP variants can share one PNG encoding within an archive.
            cache = {}
        path = Path(sources[key])
        meta = json.loads(path.with_suffix(".json").read_bytes())
        width, height = dimensions(key)
        data = path.read_bytes()
        if len(data) != width * height * 4 or meta["id"] != key:
            raise ValueError(f"Invalid capture {key}")
        png = _original_png((width, height), data, cache)
        (directory / f"{key}.png").write_bytes(png)
        records.append(
            {
                **meta,
                "pack": pack.stem,
                "source_sha256": hashlib.sha256(data).hexdigest(),
            }
        )
    (output / "textures.json").write_text(json.dumps(records, indent=1))


def edit_png(path, *, layer, optimize):
    size = dimensions(path.stem)
    with Image.open(path) as image:
        if layer != "render":
            coverage = layer == "coverage"
            if coverage:
                size = tuple(4 * n for n in size)
            if (
                image.format != "PNG"
                or image.mode not in (("L",) if coverage else ("1", "L"))
                or image.size != size
                or "transparency" in image.info
                or image.is_animated
            ):
                scale = "4x 8-bit" if coverage else "native-size"
                raise ValueError(
                    f"{path} must be a {scale} grayscale PNG without alpha"
                )
            image = image.convert("L")
            image.info.clear()
        else:
            if (
                image.format != "PNG"
                or image.mode not in ("RGB", "RGBA")
                or image.size != tuple(4 * n for n in size)
            ):
                raise ValueError(f"{path.stem} must be a 4x RGB or RGBA PNG")
            image.load()
            if not optimize:
                return path.read_bytes()
            image = image.convert("RGB")
        buf = BytesIO()
        image.save(buf, format="PNG", optimize=True)
        return buf.getvalue()


def cook(packs, edits, output, optimize=False, changed_only=False):
    index = index_packs(packs)
    changes = {}
    for layer in ("render", "brightmaps", "coverage"):
        folder = edits if layer == "render" else edits / layer
        for path in sorted(folder.glob("*.png")):
            key = path.stem
            if key not in index:
                raise ValueError(f"Unmapped texture {key}")
            payload = edit_png(path, layer=layer, optimize=optimize)
            if len(payload) > 16 * 1024**2:
                raise ValueError(f"PNG too large for Enhanced: {key}")
            changes.setdefault(index[key], {})[f"media/{layer}/{path.name}"] = payload
    if not changes:
        raise ValueError("No edits found")
    output.mkdir(parents=True)
    for path in pack_files(packs):
        if path not in changes:
            if changed_only:
                continue
            shutil.copyfile(path, output / path.name)
            continue
        with zipfile.ZipFile(path) as source:
            entries = {name: source.read(name) for name in source.namelist()}
        entries.update(changes[path])
        if sum(map(len, entries.values())) > 64 * 1024**2 or len(entries) > 1024:
            raise ValueError(
                f"{path.name} exceeds Enhanced limits ({len(entries)} members, maximum 1024). Regroup keys before cooking."
            )
        write_pack(output / path.name, entries)
    catalog(output, next(iter(index.values())).stem.split("-")[0])


def checked_file(root, path):
    # Even aliases within the project could expose saves under a public filename.
    if (
        not path.is_relative_to(root)
        or path.resolve(strict=True) != path
        or not path.is_file()
    ):
        raise ValueError("Invalid asset")
    return path


def edit_layers(data, layer):
    if layer == "bundle":
        encoded = json.loads(data)
        if not isinstance(encoded, dict) or not encoded or encoded.keys() - set(LAYERS):
            raise ValueError("Invalid bundle")
        for name, value in encoded.items():
            if not isinstance(value, str):
                raise TypeError("Expected base64 PNG data")
            png = base64.b64decode(value, validate=True)
            if not 0 < len(png) <= MAX_PNG:
                raise ValueError("Invalid PNG size")
            yield name, png
    elif layer in LAYERS and 0 < len(data) <= MAX_PNG:
        yield layer, data
    else:
        raise ValueError("Invalid layer")


def build_edit(root, edition, key, data, layer="render"):
    if edition not in EDITIONS:
        raise ValueError("Invalid edition")
    dimensions(key)
    root = root.resolve()
    packs = edition_root(root, edition) / "packs"
    records = json.loads(checked_file(root, packs / "catalog.json").read_text())[
        "packs"
    ]
    owner = next((r["file"] for r in records if key in r["textures"]), None)
    if not owner or not re.fullmatch(edition + r"-[a-z0-9-]+\.(?:zip|pk4)", owner):
        raise ValueError("Unknown render key")
    with tempfile.TemporaryDirectory() as work:
        base = Path(work) / "base"
        base.mkdir()
        shutil.copyfile(checked_file(root, packs / owner), base / owner)
        for name, png in edit_layers(data, layer):
            folder = Path(work) if name == "render" else Path(work) / name
            folder.mkdir(exist_ok=True)
            (folder / f"{key}.png").write_bytes(png)
        result = Path(work) / "result"
        cook(base, Path(work), result, optimize=True)
        return owner, (result / owner).read_bytes()


def main():
    parser = argparse.ArgumentParser(
        description=__doc__,
        epilog=(
            "For cook or optimize, place 4x RGB/RGBA edits at SOURCE/<key>.png and "
            "native-size grayscale masks at SOURCE/brightmaps/<key>.png and 4x 8-bit "
            "grayscale masks at SOURCE/coverage/<key>.png (128 or higher is visible). "
            "Layers may be edited independently."
        ),
    )
    parser.add_argument("mode", choices=("extract", "cook", "optimize"))
    for name in ("packs", "source", "output"):
        parser.add_argument(name, type=Path)
    parser.add_argument(
        "--changed-only",
        action="store_true",
        help="Only write edited archives for launch --override",
    )
    args = parser.parse_args()
    if args.mode == "extract":
        extract(args.packs, load_sources(args.source), args.output)
    else:
        cook(
            args.packs,
            args.source,
            args.output,
            args.mode == "optimize",
            args.changed_only,
        )


if __name__ == "__main__":
    main()
