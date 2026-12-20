"""Extract and cook indexed PNG edits for the Enhanced texture loader."""

import argparse
import hashlib
import json
import re
import shutil
import zipfile
from pathlib import Path

from PIL import Image

from faithful import catalog
from pack_writer import write_pack

from .styles import EDITIONS


def dimensions(key):
    match = re.fullmatch(r"([1-9][0-9]{0,3})x([1-9][0-9]{0,3})-[a-f0-9]{16}", key)
    if not match:
        raise ValueError(f"Invalid render key {key}")
    return tuple(map(int, match.groups()))


def pack_files(packs):
    files = sorted(packs.glob("*.pk4"))
    prefixes = {p.stem.split("-")[0] for p in files}
    if len(prefixes) != 1 or not prefixes.issubset(EDITIONS):
        raise ValueError("Choose one edition folder")
    return files


def index_packs(packs):
    index = {}
    for pack in pack_files(packs):
        with zipfile.ZipFile(pack) as archive:
            for name in archive.namelist():
                if not name.startswith("media/render/"):
                    continue
                key = Path(name).stem
                dimensions(key)
                if key in index:
                    raise ValueError(f"Duplicate key {key}")
                index[key] = pack
    if not index:
        raise ValueError("No replacement PNGs found")
    return index


def extract(packs, sources, output):
    output.mkdir(parents=True)
    records = []
    for key, pack in index_packs(packs).items():
        path = Path(sources[key])
        meta = json.loads(path.with_suffix(".json").read_text())
        width, height = dimensions(key)
        data = path.read_bytes()
        if len(data) != width * height * 4 or meta["id"] != key:
            raise ValueError(f"Invalid capture {key}")
        # Enhanced uses bit 31 for PS1 blending. Only the all-zero word is transparent.
        rgba = Image.frombytes("RGBA", (width, height), data)
        coverage = Image.frombytes(
            "L",
            (width, height),
            bytes(255 if v else 0 for v in memoryview(data).cast("I")),
        )
        rgba.putalpha(coverage)
        directory = output / pack.stem
        directory.mkdir(exist_ok=True)
        rgba.save(directory / f"{key}.png", compress_level=2)
        records.append(
            {
                **meta,
                "pack": pack.stem,
                "source_sha256": hashlib.sha256(data).hexdigest(),
            }
        )
    (output / "textures.json").write_text(json.dumps(records, indent=1))


def cook(packs, edits, output, optimize=False, changed_only=False):
    index = index_packs(packs)
    changes = {}
    for path in sorted(edits.glob("*.png")):
        key = path.stem
        if key not in index:
            raise ValueError(f"Unmapped texture {key}")
        with Image.open(path) as image:
            if (
                image.format != "PNG"
                or image.mode not in ("RGB", "RGBA")
                or image.size != tuple(4 * n for n in dimensions(key))
            ):
                raise ValueError(f"{key} must be a 4x RGB or RGBA PNG")
            image.load()
            if optimize:
                from io import BytesIO

                buf = BytesIO()
                image.convert("RGB").save(buf, format="PNG", optimize=True)
                payload = buf.getvalue()
            else:
                payload = path.read_bytes()
        if len(payload) > 16 * 1024**2:
            raise ValueError(f"PNG too large for Enhanced: {key}")
        changes.setdefault(index[key], {})[f"media/render/{path.name}"] = payload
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
            raise ValueError(f"{path.name} exceeds Enhanced limits")
        write_pack(output / path.name, entries)
    catalog(output, next(iter(index.values())).stem.split("-")[0])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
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
        extract(args.packs, json.loads(args.source.read_text()), args.output)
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
