"""Render alternate 4× sprite sheets without changing original timing or anchors."""

import argparse
import hashlib
import json
import re
from collections import deque
from concurrent.futures import ProcessPoolExecutor, ThreadPoolExecutor
from contextlib import nullcontext
from dataclasses import dataclass, field
from functools import cached_property
from io import BytesIO
from pathlib import Path
from time import monotonic

from PIL import Image

from texture_pack import padded_pixels

from ..sources import load_prepared
from ..styles import EDITION_INFO, EDITIONS
from . import sprite_aliases


@dataclass
class Crop:
    source: Image.Image
    paths: list[Path] = field(default_factory=list)

    @cached_property
    def rgb(self):
        # Seed the nearest-color flood only from covered texels. Keep black
        # and partially covered pixels as seeds without premultiplying RGB.
        rgba = self.source.copy()
        alpha = rgba.getchannel("A")
        if alpha.getextrema()[0] == 0:
            rgba.paste((0, 0, 0, 0), mask=alpha.point([255] + [0] * 255))
            w, h, data = padded_pixels(*rgba.size, rgba.tobytes())
            return Image.frombytes("RGB", (w, h), data)
        return rgba.convert("RGB")

    @property
    def size(self):
        return tuple(v * 4 for v in self.source.size)


def sheet_crops(task):
    frames, sheet, source = task
    folder = sheet["folder"]
    crops = {}
    doc = json.loads((frames / folder / "frames.json").read_text())
    if doc["id"] != sheet["id"] or doc["scale"] != 4:
        raise ValueError(f"Inconsistent sheet {folder}")
    seen = set()
    for row in doc["frames"]:
        name = row["file"]
        if name in seen:
            continue
        if not re.fullmatch(r"[0-9]+\.png", name):
            raise ValueError(f"Unexpected frame name {name}")
        seen.add(name)
        with Image.open(source / name) as image:
            rgba = image.convert("RGBA")
        x, y, r, b = rgba.getbbox() or (0, 0, 1, 1)
        if row["offset"] != [4 * x, 4 * y] or row["size"] != [4 * v for v in rgba.size]:
            raise ValueError(f"Rebuild sprite offsets for {folder}/{name}")
        tile = rgba.crop((x, y, r, b))
        key = f"{tile.width}x{tile.height}-{hashlib.sha256(tile.tobytes()).hexdigest()}"
        crop = crops.setdefault(key, Crop(tile))
        relative = Path(folder) / name
        with Image.open(frames / relative) as original:
            if original.size != crop.size:
                raise ValueError(f"Unexpected frame size {relative}")
        crop.paths.append(relative)
    if len(seen) != sheet["unique"]:
        raise ValueError(f"Inconsistent frame count {folder}")
    return crops


def collect(root, workers=1):
    """Decode each source sheet once, preserving manifest order across worker counts."""
    prepared = load_prepared(root / "work/t2-prepared", "sprites")
    sources = {row["id"]: Path(row["frames_dir"]) for row in prepared["sprites"]}
    frames = root / "frames"
    tasks = []
    folders = set()
    for sheet in json.loads((frames / "index.json").read_text()):
        folder = sheet["folder"]
        if folder in folders or not re.fullmatch(r"[a-zA-Z0-9_-]+", folder):
            raise ValueError(f"Unexpected sheet name {folder}")
        folders.add(folder)
        tasks.append((frames, sheet, sources[sheet["id"]]))
    if not tasks:
        raise ValueError("No sprite frames")
    pool = (
        ProcessPoolExecutor(min(workers, len(tasks))) if workers > 1 else nullcontext()
    )
    crops = {}
    with pool as executor:
        batches = (
            executor.map(sheet_crops, tasks) if executor else map(sheet_crops, tasks)
        )
        for group in batches:
            for key, crop in group.items():
                if key in crops:
                    crops[key].paths.extend(crop.paths)
                else:
                    crops[key] = crop
    if not crops:
        raise ValueError("No sprite frames")
    return crops


def batches(crops):
    batch = {}
    pixels = 0
    for key in sorted(crops, key=lambda k: crops[k].size):
        crop = crops[key]
        area = crop.source.width * crop.source.height
        if batch and (len(batch) >= 128 or pixels + area > 262144):
            yield batch
            batch = {}
            pixels = 0
        batch[key] = crop
        pixels += area
    if batch:
        yield batch


def coverage(crop, edition):
    # Premultiplied RGBA bicubic resizes the alpha channel independently.
    mode = (
        Image.Resampling.NEAREST
        if edition in ("remaster", "contours")
        else Image.Resampling.BICUBIC
    )
    return crop.source.getchannel("A").resize(crop.size, mode)


def write_crop(stage, crop, image, edition):
    if image.size != crop.size or image.mode != "RGB":
        raise ValueError(f"Invalid 4× RGB output for {crop.paths[0]}")
    alpha = coverage(crop, edition)
    frame = image.convert("RGBA")
    frame.putalpha(alpha)
    frame.paste((0, 0, 0, 0), mask=alpha.point([255] + [0] * 255))
    data = BytesIO()
    frame.save(data, format="PNG", compress_level=1)
    primary = stage / crop.paths[0]
    png = data.getvalue()
    sprite_aliases.publish(primary, png)
    for path in crop.paths[1:]:
        sprite_aliases.publish(stage / path, png, primary)


def recipe(edition):
    # Bump pipeline for any shared change to source preparation or RGBA output.
    return {"pipeline": 1, "revision": EDITION_INFO[edition].get("revision", 1)}


def stored_recipe(layer):
    metadata = layer / "render.json"
    if metadata.is_symlink():
        raise ValueError(f"Unexpected recipe link {metadata}")
    if not metadata.exists():
        return {"pipeline": 1, "revision": 1}
    return json.loads(metadata.read_text())


def manifest_for(edition, crops):
    records = {key: [str(p) for p in crop.paths] for key, crop in crops.items()}
    return {"edition": edition, "crops": records}


def complete(path, size):
    try:
        if path.is_symlink():
            return False
        with Image.open(path, formats=["PNG"]) as image:
            if image.mode != "RGBA" or image.size != size:
                return False
            image.verify()
            return True
    except (OSError, SyntaxError, ValueError):
        return False


def render(root, crops, edition, model_factory=None, workers=6):
    if edition == "bicubic":
        return root / "frames"
    if edition not in EDITIONS:
        raise ValueError(f"Unknown sprite edition {edition}")
    destination = root / "sprite-editions" / edition
    stage = destination.with_name(f".{edition}.partial")
    manifest = json.dumps(manifest_for(edition, crops), sort_keys=True)
    for folder in (destination.parent, destination, stage):
        if folder.is_symlink():
            raise ValueError(f"Unexpected generated directory link at {folder}")
    existing = destination if destination.exists() else stage
    if (existing / "manifest.json").exists() and stored_recipe(existing) != recipe(
        edition
    ):
        raise ValueError(
            f"Stale {edition} sprite recipe in {existing}. Rebuild in a fresh root."
        )
    if destination.exists():
        if (destination / "manifest.json").read_text() != manifest:
            raise ValueError(
                f"Different source frames already published in {destination}"
            )
        return destination
    stage.mkdir(parents=True, exist_ok=True)
    state = stage / "manifest.json"
    for folder in {p.parent for crop in crops.values() for p in crop.paths}:
        if (stage / folder).is_symlink():
            raise ValueError(f"Unexpected generated directory link at {stage / folder}")
    if state.exists():
        if state.read_text() != manifest:
            raise ValueError(f"Different sources in unfinished render {stage}")
        todo = {
            key: crop
            for key, crop in crops.items()
            if not all(complete(stage / p, crop.size) for p in crop.paths)
        }
    else:
        sprite_aliases.publish(
            stage / "render.json", json.dumps(recipe(edition)).encode()
        )
        sprite_aliases.publish(state, manifest.encode())
        todo = crops
    for folder in {p.parent for crop in todo.values() for p in crop.paths}:
        (stage / folder).mkdir(exist_ok=True)
    if todo:
        if model_factory is None:
            from ..processing.treatment import Treatment

            model_factory = Treatment
        model = model_factory(edition)
        with ThreadPoolExecutor(max_workers=workers) as pool:
            next_update = monotonic() + 5
            processed = 0
            pending = deque()
            for batch in batches(todo):
                output = model.render(
                    {k: c.rgb for k, c in batch.items()}, group="sprites"
                )
                if output.keys() != batch.keys():
                    raise ValueError(f"Incomplete {edition} sprite batch")
                processed += len(batch)
                if monotonic() >= next_update:
                    print(
                        f"{edition} · {processed:,} of {len(todo):,} crops", flush=True
                    )
                    next_update = monotonic() + 5
                for key, crop in batch.items():
                    pending.append(
                        pool.submit(write_crop, stage, crop, output[key], edition)
                    )
                    if len(pending) >= 128:
                        pending.popleft().result()
            for future in pending:
                future.result()
    stage.rename(destination)
    return destination


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("editions", nargs="*", metavar="EDITION")
    parser.add_argument("--workers", type=int, default=6)
    action = parser.add_mutually_exclusive_group()
    action.add_argument(
        "--audit",
        action="store_true",
        help="Verify complete generated previews and estimate duplicate storage without writing",
    )
    action.add_argument(
        "--deduplicate",
        action="store_true",
        help="Verify, then hardlink byte-identical aliases within each generated edition",
    )
    args = parser.parse_args()
    editions = args.editions or EDITIONS
    if args.workers < 1 or set(editions) - set(EDITIONS) - {"bicubic"}:
        parser.error(f"Choose a positive worker count and editions from {EDITIONS}")
    maintenance = args.audit or args.deduplicate
    if maintenance and "bicubic" in editions:
        parser.error(
            "Maintenance applies only to generated sprite-editions, never frames"
        )
    crops = collect(args.root, args.workers)
    print(
        len(crops),
        "unique crops for",
        sum(len(c.paths) for c in crops.values()),
        "files",
        flush=True,
    )
    for edition in editions:
        print(edition, "started", flush=True)
        if maintenance:
            layer = args.root / "sprite-editions" / edition
            report = sprite_aliases.audit(
                layer, crops, manifest_for(edition, crops), apply=args.deduplicate
            )
            action = "linked" if args.deduplicate else "eligible"
            print(
                f"{edition} · {report.files:,} PNGs · {report.linked:,} already linked · "
                f"{report.candidates:,} {action} ({report.reclaimable:,} bytes) · "
                f"{report.variants:,} variants preserved · "
                f"{report.allocated:,} bytes before maintenance",
                flush=True,
            )
        else:
            print(render(args.root, crops, edition, workers=args.workers), flush=True)


if __name__ == "__main__":
    main()
