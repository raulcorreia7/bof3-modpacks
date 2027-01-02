"""Stage actor cells from studio.actors.character_sources independently of the live game.

Run in the mods directory with the ComfyUI interpreter. Keep the actor input
folder available and use an empty stage on the project's filesystem. The
default paths are build/validation/character-packs/sources and
build/validation/character-stage. Use --sources and --stage to change them.

    export OMP_NUM_THREADS=1 MKL_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1
    python -m studio character_stage prepare
    python -m studio character_stage render --edition faithful
    python -m studio character_stage verify --edition faithful

Repeat render for each installed edition in its own process. It resumes
completed previews after interruptions. Use a new stage after changing a
recipe. Generated PNG aliases share storage, so keep edits in separate files.

    python -m studio character_stage verify
    python -m studio character_stage publish --root ~/bof3-tools

Only publish updates the project. It checks all editions, then delegates the
merge and rollback to studio.extend.publish. Rebuild dependent gallery data
afterwards. A published key cannot be added a second time.
"""

import argparse
import hashlib
import json
import os
import shutil
import tempfile
from collections import defaultdict, deque
from concurrent.futures import ProcessPoolExecutor
from itertools import islice
from multiprocessing import get_context
from pathlib import Path
from time import monotonic

import numpy as np
from PIL import Image

from faithful import catalog, collect
from pack_writer import write_pack
from texture_pack import MAX_PACK_BYTES, padded_pixels

from .. import extend
from ..paths import STUDIO_DIR, build_root, studio_root
from ..processing.networks import MODELS
from ..sources import local_path
from ..styles import EDITION_INFO, EDITIONS, edition_root, installed
from ..textures import dimensions
from ..verify import verify_originals, verify_textures

GROUPS = ("heroes", "forms", "enemies")
BUILD = STUDIO_DIR.parent / "build/validation"
WRITERS = 7


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def record(path, value):
    temp = path.with_suffix(".tmp")
    temp.write_text(json.dumps(value, separators=(",", ":")), encoding="utf-8")
    temp.replace(path)


def cells(sources, group, draws):
    # collect also verifies Enhanced's native FNV key, including every STP bit.
    files = collect([(group, sources / group)])
    unique = defaultdict(list)
    for key, (_, path) in files.items():
        w, h = dimensions(key)
        raw = path.read_bytes()
        sha = hashlib.sha256(raw).hexdigest()
        if (
            draws[key]["owner"] != group
            or draws[key]["sha256"] != sha
            or len(raw) != w * h * 4
        ):
            raise ValueError(f"Inconsistent source {key}")
        # A nonzero word is visible, including pure black carrying the STP bit.
        # Compare dimensions, RGB and exact coverage before aliasing any PNG.
        rgba = np.frombuffer(raw, dtype=np.uint8).reshape((-1, 4)).copy()
        rgba[:, 3] = np.any(rgba, axis=1) * 255
        unique[w, h, rgba.tobytes()].append(key)
    expected = {key for key, entry in draws.items() if entry["owner"] == group}
    if expected != files.keys():
        raise ValueError(f"Missing sources for {group}")
    return sorted(
        unique.items(),
        key=lambda item: (draws[item[1][0]]["characters"][0], item[1][0]),
    )


def prepare(root, sources, stage):
    if (stage / "plan.json").exists():
        raise FileExistsError("Use a fresh stage for a new plan")
    existing = {
        r["id"]: r["source_sha256"] for r in read(root / "originals/textures.json")
    }
    draws = read(sources / "index.json")["draws"]
    for key, entry in draws.items():
        if entry["owner"] in GROUPS:
            if key in existing:
                raise ValueError(f"Already installed {key}")
        elif existing.get(key) != entry["sha256"]:
            raise ValueError(f"Missing indexed cell {key}")
    stage.mkdir(exist_ok=True, parents=True)
    records = []
    plan = {}
    with (stage / "tiles.bin").open("wb") as tiles:
        for group in GROUPS:
            part = count = pixels = 0
            jobs = cells(sources, group, draws)
            for (w, h, rgba), keys in jobs:
                if (
                    count == 0
                    or count + len(keys) > 890
                    or pixels + w * h * len(keys) > 230000
                ):
                    part += 1
                    count = pixels = 0
                    label = f"{group}-{part:02}"
                    folder = stage / "originals" / ("faithful-" + label)
                    folder.mkdir(parents=True, exist_ok=True)
                    plan[label] = []
                count += len(keys)
                pixels += w * h * len(keys)
                im = Image.frombytes("RGBA", (w, h), rgba)
                master = folder / (keys[0] + ".png")
                im.save(master, compress_level=2)
                for key in keys:
                    if key != keys[0]:
                        alias = folder / (key + ".png")
                        if not alias.exists():
                            alias.hardlink_to(master)
                    meta = read(sources / group / (key + ".json"))
                    records.append(
                        {
                            **meta,
                            "pack": folder.name,
                            "source_sha256": draws[key]["sha256"],
                        }
                    )
                plan[label].append([tiles.tell(), keys])
                tiles.write(padded_pixels(w, h, rgba)[2])
                tiles.write(im.getchannel("A").tobytes())
            print(
                group,
                part,
                "packs,",
                len(jobs),
                "unique,",
                len(records),
                "total keys",
                flush=True,
            )
    record(stage / "originals/textures.json", records)
    source = sources.relative_to(root) if sources.is_relative_to(root) else sources
    record(stage / "plan.json", {"sources": str(source), "packs": plan})


def chunks(items, count):
    iterator = iter(items)
    while part := list(islice(iterator, count)):
        yield part


def channels(data, offset, size):
    w, h = size
    split = offset + w * h * 3
    return Image.frombytes("RGB", size, data[offset:split]), data[split : split + w * h]


def save_tiles(records):
    for path, mask, output in records:
        w, h = dimensions(path.stem)
        if output.mode != "RGB" or output.size != (4 * w, 4 * h):
            raise ValueError(f"Bad output {path}")
        image = output.convert("RGBA")
        alpha = Image.frombytes("L", (w, h), mask).resize(
            image.size, Image.Resampling.NEAREST
        )
        image.putalpha(alpha)
        temp = path.with_suffix(".tmp")
        image.save(temp, format="PNG", compress_level=3)
        temp.replace(path)


def process(treatment, group, jobs):
    rgb = {path: source for path, source, _ in jobs}
    output = treatment.render(rgb, group)
    return [(path, mask, output[path]) for path, _, mask in jobs]


def cpu_batch(edition, group, jobs):
    from ..processing.treatment import Treatment

    save_tiles(process(Treatment(edition), group, jobs))


def render_group(pool, edition, model, group, tiles, records, writers):
    pending = deque()
    # Group equal image sizes before inference and keep GPU work in the parent.
    records.sort(key=lambda r: r[0])
    for part in chunks(records, 2048 if model else 96):
        jobs = [(path, *channels(tiles, offset, size)) for size, offset, path in part]
        if model:
            for batch in chunks(process(model, group, jobs), 96):
                pending.append(pool.submit(save_tiles, batch))
        else:
            pending.append(pool.submit(cpu_batch, edition, group, jobs))
        while len(pending) > 2 * writers:
            pending.popleft().result()
    for future in pending:
        future.result()


def pack_folder(dest, edition, label, rows):
    stem = f"{edition}-{label}"
    folder = dest / "upscaled" / stem
    manifest = f'api_version = 1\nid = "{stem}"\nname = "{EDITION_INFO[edition]["label"]} {label.replace("-", " ").title()}"\ntextures = true\n'
    entries = {"mod.toml": manifest.encode()}
    for _, keys in rows:
        first = folder / (keys[0] + ".png")
        payload = first.read_bytes()
        for key in keys:
            if key != keys[0]:
                alias = folder / (key + ".png")
                if not alias.exists():
                    alias.hardlink_to(first)
                elif not alias.samefile(first):
                    raise ValueError(f"Alias conflict {alias}")
            entries[f"media/render/{key}.png"] = payload
    if len(entries) > 1024 or sum(map(len, entries.values())) > MAX_PACK_BYTES:
        raise ValueError(f"Oversize pack {stem}")
    path = dest / "packs" / (stem + ".zip")
    temp = path.with_suffix(".tmp")
    write_pack(temp, entries)
    temp.replace(path)


def render(stage, edition, writers=None):
    from ..processing.treatment import Treatment

    writers = writers or WRITERS
    start = monotonic()
    dest = edition_root(stage, edition)
    packs = dest / "packs"
    if (packs / "catalog.json").exists():
        print(f"{edition} already staged", flush=True)
        return
    packs.mkdir(parents=True, exist_ok=True)
    layout = read(stage / "plan.json")["packs"]
    tiles = (stage / "tiles.bin").read_bytes()
    model = None
    if edition in MODELS or edition == "rework":
        import torch

        if torch.cuda.is_available():
            torch.cuda.set_per_process_memory_fraction(
                min(
                    1.0, 15 * 1024**3 / torch.cuda.get_device_properties(0).total_memory
                )
            )
        model = Treatment(edition)
    print(f"{edition} start", flush=True)
    with ProcessPoolExecutor(writers, mp_context=get_context("spawn")) as pool:
        for group in GROUPS:
            records = []
            for label, rows in layout.items():
                if not label.startswith(group + "-"):
                    continue
                folder = dest / "upscaled" / f"{edition}-{label}"
                folder.mkdir(parents=True, exist_ok=True)
                for offset, keys in rows:
                    path = folder / (keys[0] + ".png")
                    if not path.exists():
                        records.append((dimensions(keys[0]), offset, path))
            render_group(pool, edition, model, group, tiles, records, writers)
            print(
                f"{edition} {group} {len(records)} rendered in {monotonic() - start:.1f}s cumulative",
                flush=True,
            )
        jobs = [
            pool.submit(pack_folder, dest, edition, label, rows)
            for label, rows in layout.items()
        ]
        for job in jobs:
            job.result()
    catalog(packs, edition)
    print(
        f"{edition} staged {len(layout)} packs in {monotonic() - start:.1f}s",
        flush=True,
    )


def verify(root, stage, editions):
    originals = verify_originals(stage, complete=True)
    plan = read(stage / "plan.json")
    source_root = local_path(root, plan["sources"])
    sources = {}
    for key, meta in originals.items():
        group = meta["pack"].split("-")[1]
        path = source_root / group / (key + ".bin")
        if hashlib.sha256(path.read_bytes()).hexdigest() != meta["source_sha256"]:
            raise ValueError(f"Native source changed: {path}")
        sources[key] = str(path)
    existing = {r["id"] for r in read(root / "originals/textures.json")}
    if existing.intersection(sources):
        raise ValueError("An actor key is already installed")
    for edition in editions:
        current = edition_root(root, edition) / "packs"
        if extend.index_packs(current).keys() != existing:
            raise ValueError(f"{edition} keys differ from original index")
        if (
            len([p for p in current.iterdir() if p.suffix.lower() in (".zip", ".pk4")])
            + len(plan["packs"])
            > 256
        ):
            raise ValueError(f"{edition} would exceed 256 archives")
        verify_textures(stage, edition, originals=originals)
    return sources


def publish(root, stage):
    editions = installed(root)
    if not editions or editions != installed(stage):
        raise ValueError("Stage must cover exactly the installed editions")
    sources = verify(root, stage, editions)
    # Keep only aliases within each installed folder. No PNG or archive inode
    # should stay shared with the staging project after a successful merge.
    aliases = {}

    def clone(source, destination):
        stat = os.stat(source)
        if stat.st_nlink > 1:
            key = (stat.st_dev, stat.st_ino)
            first = aliases.setdefault(key, destination)
            if first != destination:
                os.link(first, destination)
                return
        shutil.copyfile(source, destination)

    with tempfile.TemporaryDirectory(dir=root) as folder:
        work = Path(folder)
        shutil.copytree(stage / "originals", work / "originals", copy_function=clone)
        shutil.copytree(stage / "editions", work / "editions", copy_function=clone)
        return extend.publish(root, work, editions, sources)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("prepare", "render", "verify", "publish"))
    parser.add_argument("--root", type=Path, default=studio_root())
    parser.add_argument(
        "--sources", type=Path, default=BUILD / "character-packs/sources"
    )
    parser.add_argument("--stage", type=Path, default=BUILD / "character-stage")
    parser.add_argument(
        "--edition",
        choices=EDITIONS,
        help="Render a single edition or limit verification",
    )
    parser.add_argument(
        "--jobs",
        type=int,
        choices=range(1, WRITERS + 1),
        help="Limit concurrent PNG and pack writers during render",
    )
    args = parser.parse_args()
    root, stage, sources = (
        args.root.resolve(),
        args.stage.resolve(),
        args.sources.resolve(),
    )
    if (
        root.is_relative_to(stage)
        or sources.is_relative_to(stage)
        or stage.is_relative_to(sources)
        or (
            stage.is_relative_to(root)
            and stage != build_root(root) / "validation/character-stage"
        )
    ):
        parser.error("Use a separate staging directory")
    if args.action == "render":
        if not args.edition:
            parser.error("Select one --edition per render process")
        render(stage, args.edition, args.jobs)
    elif args.jobs:
        parser.error("--jobs only applies to render")
    elif args.action == "verify":
        editions = [args.edition] if args.edition else installed(root)
        verify(root, stage, editions)
    elif args.edition:
        parser.error("--edition only applies to render or verify")
    elif args.action == "prepare":
        prepare(root, sources, stage)
    else:
        print(publish(root, stage), "combined keys")


if __name__ == "__main__":
    main()
