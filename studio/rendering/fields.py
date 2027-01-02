"""Capture matched field controls and texture editions on disposable memory cards.

Run from the mods directory. Choose --modes for a preview, then run without
it to verify the complete index. Unchanged routes reuse verified captures.

In field_views.json, routes maps each field_routes.json trajectory to its
area IDs and capture VBlanks. camera_cells changes the [x, y] coordinates
of selected rooms. single_rooms defines independent warps for isolated views.
"""

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import tempfile
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
from functools import partial
from pathlib import Path
from zipfile import ZipFile

from PIL import Image

from capture_fields import CONTROL, MANIFEST
from pack_writer import write_pack

from .. import paths
from ..launch import select
from ..styles import edition_root
from .comparison import MODES, edition_for, settings
from .frames import stage_group
from .routes import capture_env, checked_report, ensure_route, route_error

MATRIX = "field-matrix"
ROUTES = paths.MODS_DIR / "field_routes.json"

VIEWS = paths.STUDIO_DIR / "field_views.json"


def field_at(images, tick):
    """Match the loaded room even when a shared fishing or communication overlay follows."""
    for row in reversed(images):
        if row["vblank"] > tick:
            continue
        name = row["image"]
        if name in {"emi/world00/area030/04", "emi/world00/area030/05"}:
            continue
        match = re.search(r"world\d+/(area\d{3})/", name)
        if match:
            return match[1], name
    raise ValueError(f"No area loaded at VBlank {tick}")


def area_at(images, tick):
    return field_at(images, tick)[0]


def score(png):
    with Image.open(png) as image:
        luma = image.convert("L")
        return luma.entropy() * (1 - luma.histogram()[0] / (luma.width * luma.height))


def choose(candidates):
    # Group similarly clear shots to avoid replaying the same map in every route.
    eligible = defaultdict(dict)
    for area, entries in candidates.items():
        cutoff = 0.95 * max(e[0] for e in entries)
        for quality, route, tick in sorted(entries):
            if quality >= cutoff:
                eligible[route][area] = tick
    plan = {}
    remaining = set(candidates)
    while remaining:
        route = max(eligible, key=lambda r: len(remaining.intersection(eligible[r])))
        plan[route] = {
            area: tick
            for area, tick in eligible.pop(route).items()
            if area in remaining
        }
        remaining.difference_update(plan[route])
    return plan


def plan_routes(validation, routes):
    candidates = defaultdict(list)
    for name in sorted(routes):
        folder = validation / "controls" / name
        images = checked_report(folder)["images"]
        for path in sorted(folder.glob("shot-*.png")):
            tick = int(path.stem[5:])
            area = area_at(images, tick)
            quality = score(path)
            if quality > 0:
                candidates[area].append((quality, name, tick))
    # A stalled area005 transition shifts the last four shots past their old capture times.
    for index, tick in enumerate((5290, 5710, 6130, 6550), 6):
        candidates[f"area{index:03}"].append((0, "middle000", tick))
    return choose(candidates)


def link_pack(source, folder):
    dest = folder / source.name
    try:
        dest.hardlink_to(source)
    except FileExistsError:
        raise
    except OSError:
        shutil.copyfile(source, dest)


def capture(
    binary, disc, script, seed, dest, steps, ticks, packs, mode, *, asset_pack=None
):
    with tempfile.TemporaryDirectory(dir=dest.parent) as tmp:
        work = Path(tmp)
        saves = work / "saves"
        shutil.copytree(seed, saves)
        values = ",".join(f"{{{area},{x},{y}}}" for area, x, y in steps)
        write_pack(
            work / "fieldscan.zip",
            {
                "mod.toml": MANIFEST,
                "scripts/control.luau": (CONTROL % ("{" + values + "}")).encode(),
            },
        )
        args = ["--mod", "fieldscan"]
        if asset_pack is not None:
            args.extend(["--asset-pack", asset_pack])
        for path in sorted(packs):
            link_pack(path, work)
            args.extend(["--mod", path.stem])
        if mode == "plain":
            args.extend(["--dump-textures", work / "textures"])
        cmd = [
            binary,
            "--headless",
            "--fast-cd-load",
            *settings(mode),
            "--mods-dir",
            work,
            *args,
            "--input",
            script,
            "--frames",
            str(max(ticks) + 48),
            "--shot",
            ",".join(map(str, sorted(ticks))),
            "--out",
            dest,
            disc,
        ]
        env = capture_env(work)
        subprocess.run(cmd, env=env, check=True, timeout=120)
        if mode == "plain":
            keys = sorted(path.stem for path in (work / "textures").glob("*.bin"))
            (dest / "keys.json").write_text(json.dumps(keys))


def validate(folder, areas, reference=None, mode=None):
    report = json.loads((folder / "report.json").read_text())
    images = report["images"]
    log = (folder / "log.txt").read_text()
    if report["reason"] != "frames reached" or route_error(log, report):
        raise ValueError(f"Unfinished run {folder}")
    if mode is None:
        mode = "plain" if reference is None else "faithful"
    if ("Using replacement texture" in log) != (edition_for(mode) is not None):
        raise ValueError(f"Unexpected replacement state {folder}")
    if reference is not None and images != reference:
        raise ValueError(f"Diverged from control {folder}")
    if sorted(row["vblank"] for row in report["artifacts"]["shots"]) != sorted(
        areas.values()
    ):
        raise ValueError(f"Unexpected shots {folder}")
    for area, tick in areas.items():
        path = folder / f"shot-{tick}.png"
        if area_at(images, tick) != area:
            raise ValueError(
                f"Wrong area {path} (expected {area}, saw {area_at(images, tick)})"
            )
        with Image.open(path) as image:
            size = (320, 240) if mode == "original" else (1280, 960)
            bounds = image.convert("RGB").getbbox()
            if image.size != size or not bounds:
                raise ValueError(f"Invalid frame {path}")
            # A warp outside the room still renders the hero over black.
            if (
                bounds[2] - bounds[0] < size[0] // 4
                and bounds[3] - bounds[1] < size[1] // 4
            ):
                raise ValueError(f"Missing field scenery {path}")
    return images


def digest(path):
    if path.is_dir():
        # Enhanced also accepts an extracted disc directory.
        signature = hashlib.sha256()
        for file in sorted(path.rglob("*")):
            if file.is_file():
                signature.update(file.relative_to(path).as_posix().encode())
                signature.update(digest(file).encode())
        return signature.hexdigest()
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def engine_inputs(binary, disc):
    """Fingerprint Enhanced, its active module and the media behind a cue sheet."""
    files = [binary, disc]
    if module := os.getenv("GAME_MODULE_PATH"):
        files.append(Path(module))
    else:
        for name in ("game.so", "game.dll", "game.dylib"):
            path = binary.resolve().with_name(name)
            if path.is_file():
                files.append(path)
    if disc.suffix.lower() == ".cue":
        tracks = re.findall(r'(?im)^\s*FILE\s+"([^"]+)"', disc.read_text())
        files.extend(disc.parent / name for name in tracks)
    signatures = {}
    for i, path in enumerate(files):
        key = path.name if path.name not in signatures else f"{i}/{path.name}"
        signatures[key] = digest(path)
    return signatures


def inputs(args):
    files = engine_inputs(args.binary, args.disc)
    files[args.input.name] = digest(args.input)
    files.update({p.name: digest(p) for p in sorted(args.seed.glob("*.mcr"))})
    return {
        "files": files,
        "control": hashlib.sha256(MANIFEST + CONTROL.encode()).hexdigest(),
    }


def index_packs(root, edition, keys, snapshot):
    """Fingerprint the selected image and its sidecars independently of pack boundaries."""
    packs = edition_root(root, edition) / "packs"
    # An editor may atomically replace or regroup packs during a long sweep.
    link_pack(packs / "catalog.json", snapshot)
    for path in sorted(
        p
        for p in packs.iterdir()
        if p.is_file() and p.suffix.lower() in (".zip", ".pk4")
    ):
        link_pack(path, snapshot)
    select(snapshot, "4x", [], edition)
    table = {}
    for row in json.loads((snapshot / "catalog.json").read_text())["packs"]:
        selected = keys.intersection(row["textures"])
        if not selected:
            continue
        path = snapshot / row["file"]
        with ZipFile(path) as archive:
            members = set(archive.namelist())
            for key in selected:
                if key in table:
                    raise ValueError(f"Duplicate draw {key} in {edition}")
                signature = hashlib.sha256(archive.read(f"media/render/{key}.png"))
                for kind in ("brightmaps", "coverage"):
                    name = f"media/{kind}/{key}.png"
                    if name in members:
                        signature.update(name.encode())
                        signature.update(archive.read(name))
                table[key] = (path, signature.hexdigest())
    missing = keys.difference(table)
    if missing:
        raise ValueError(f"{edition} has {len(missing)} unmapped field draws")
    return table


def artifacts(folder, areas, mode):
    names = ["report.json", "log.txt", *(f"shot-{tick}.png" for tick in areas.values())]
    if mode == "plain":
        names.append("keys.json")
    return {name: digest(folder / name) for name in names}


def current(folder, signature, areas, mode):
    try:
        proof = json.loads((folder / "proof.json").read_text())
        if proof["inputs"] != signature or proof["outputs"] != artifacts(
            folder, areas, mode
        ):
            return False
        checked_report(folder)
        return True
    except (FileNotFoundError, KeyError, TypeError, ValueError):
        return False


def replay(args, common, mode, table, spec):
    name, steps, areas = spec
    route = args.validation / MATRIX / name
    route.mkdir(exist_ok=True)
    folder = route / mode
    reference = None
    if mode != "plain":
        reference = json.loads((route / "plain/report.json").read_text())["images"]
    keys = json.loads((route / "plain/keys.json").read_text()) if table else []
    packs = {table[key][0] for key in keys}
    signature = {
        **common,
        "steps": steps,
        "areas": areas,
        "settings": settings(mode),
        "textures": hashlib.sha256(
            "".join(key + table[key][1] for key in keys).encode()
        ).hexdigest(),
    }
    if current(folder, signature, areas, mode):
        if (
            reference is not None
            and json.loads((folder / "report.json").read_text())["images"] != reference
        ):
            raise ValueError(f"Diverged from control {folder}")
        return False
    if folder.exists() and not (folder / "proof.json").is_file():
        raise ValueError(f"Unrecognized capture folder {folder}")
    with tempfile.TemporaryDirectory(dir=route) as work:
        staged = Path(work) / mode
        capture(
            args.binary,
            args.disc,
            args.input,
            args.seed,
            staged,
            steps,
            areas.values(),
            packs,
            mode,
        )
        validate(staged, areas, reference, mode)
        log = (staged / "log.txt").read_text()
        enabled = set(re.findall(r"mods\s+(\S+) enabled", log))
        if enabled != {"fieldscan", *(path.stem for path in packs)}:
            raise ValueError(f"Unexpected selection in {folder}")
        if mode == "plain" and not json.loads((staged / "keys.json").read_text()):
            raise ValueError(f"No rendered textures captured in {name}")
        proof = {"inputs": signature, "outputs": artifacts(staged, areas, mode)}
        (staged / "proof.json").write_text(json.dumps(proof, indent=2))
        # A partial refresh cannot certify a complete comparison. The previous
        # published gallery and the original field4x captures remain available.
        (route.parent / "index.json").unlink(missing_ok=True)
        previous = Path(work) / "previous"
        if folder.exists():
            folder.rename(previous)
        try:
            staged.rename(folder)
        except OSError:
            if previous.exists():
                previous.rename(folder)
            raise
    return True


def records(dest, jobs, modes):
    rows = []
    for name, _, areas in jobs:
        images = json.loads((dest / name / "plain/report.json").read_text())["images"]
        for area, tick in areas.items():
            rows.append(
                {
                    "area": area,
                    "route": name,
                    "tick": tick,
                    "asset": field_at(images, tick)[1],
                    "shots": {mode: f"{name}/{mode}/shot-{tick}.png" for mode in modes},
                }
            )
    return sorted(rows, key=lambda row: row["area"])


def stage_area(root, source, row):
    """Keep 1× captures native until the gallery needs a common comparison size."""
    area = row["area"]
    shots = row["shots"]
    if not re.fullmatch(r"area[0-9]{3}", area) or set(shots).difference(MODES):
        raise ValueError(f"Unknown comparison in {area}")
    baseline = "original" if "original" in shots else "plain"
    folder = root / "scenes" / "field4x" / area
    sources = {mode: source / path for mode, path in shots.items()}
    measurements = stage_group(folder, area, sources, baseline, {"original"})
    editions = [mode for mode in shots if mode != baseline]
    if baseline == "original":
        editions.insert(0, baseline)
    prefix = folder.relative_to(root).as_posix()
    return [
        [
            f"field4x-{edition}",
            area,
            row["tick"],
            row["asset"],
            *measurements[edition],
            f"{prefix}/{baseline}.png",
            f"{prefix}/{edition}.png",
        ]
        for edition in editions
    ]


def selected_rows(source, index="selection.json"):
    """Reject an outdated index while any of its camera routes are changing."""
    rows = json.loads((source / index).read_text())
    if not rows:
        raise ValueError("Empty field selection")
    modes = list(rows[0]["shots"])
    plan = json.loads((source / "plan.json").read_text())
    jobs = [(name, None, areas) for name, areas in plan.items()]
    if "plain" not in modes or rows != records(source, jobs, modes):
        raise ValueError("Stale field selection")
    for name, areas in plan.items():
        route = source / name
        base = json.loads((route / "plain/proof.json").read_text())["inputs"]
        images = json.loads((route / "plain/report.json").read_text())["images"]
        for mode in modes:
            folder = route / mode
            proof = json.loads((folder / "proof.json").read_text())
            expected = {
                **base,
                "areas": areas,
                "settings": settings(mode),
                "textures": proof["inputs"]["textures"],
            }
            if (
                not current(folder, expected, areas, mode)
                or images != json.loads((folder / "report.json").read_text())["images"]
            ):
                raise ValueError(f"Stale field selection in {folder}")
    return rows


def field_rows(root, validation, *, selection=False):
    source = validation / MATRIX
    index = "selection.json" if selection else "index.json"
    if not selection and not (source / index).is_file():
        source = validation / "field4x"
    if selection or (source.name == MATRIX and (source / "plan.json").is_file()):
        rows = selected_rows(source, index)
    else:
        rows = json.loads((source / index).read_text())
    with ThreadPoolExecutor(3) as pool:
        for records in pool.map(partial(stage_area, root, source), rows):
            yield from records


def create_seed(args, folder):
    """Generate an isolated memory card using the bundled save-and-load route."""
    script = args.input.with_name("save-and-load.txt")
    if not script.is_file():
        script = ensure_route("save-and-load", root=getattr(args, "root", None))
    with tempfile.TemporaryDirectory(dir=folder.parent) as temp:
        staged = Path(temp) / "seed"
        capture_seed(args, staged, script)
        staged.rename(folder)
    return folder / "saves"


def capture_seed(args, folder, script):
    saves = folder / "saves"
    saves.mkdir(parents=True)
    env = capture_env(folder)
    subprocess.run(
        [
            args.binary,
            "--headless",
            "--fast-cd-load",
            "--internal-res",
            "2",
            "--input",
            script,
            "--frames",
            "93000",
            "--out",
            folder / "log",
            args.disc,
        ],
        env=env,
        check=True,
        timeout=180,
    )
    report = json.loads((folder / "log/report.json").read_text())
    log = (folder / "log/log.txt").read_text()
    if (
        report["reason"] != "frames reached"
        or route_error(log, report)
        or not (saves / "card1.mcr").is_file()
    ):
        raise ValueError(f"Unfinished camp save route {script}")


def camera_steps(steps, areas, cameras):
    """Keep untargeted transition steps unchanged, even on a shared route."""
    cells = []
    for area, x, y in steps:
        key = f"area{area:03}"
        if key in areas:
            x, y = cameras.get(key, (x, y))
        cells.append([area, x, y])
    return cells


def write_index(path, data):
    with tempfile.TemporaryDirectory(dir=path.parent) as temp:
        staged = Path(temp) / path.name
        staged.write_text(json.dumps(data, indent=2))
        staged.replace(path)


def route_jobs(args, dest):
    views = json.loads(VIEWS.read_text())
    routes = json.loads(ROUTES.read_text())
    plan = plan_routes(args.validation, routes) if args.discover else views["routes"]
    for name, room in views["single_rooms"].items():
        area = room["area"]
        x, y = room["cell"]
        routes[name] = {"steps": [[area, x, y]]}
        for targets in plan.values():
            targets.pop(f"area{area:03}", None)
        plan[name] = {f"area{area:03}": room["tick"]}
    plan = {name: areas for name, areas in plan.items() if areas}
    if args.only and set(args.only) - plan.keys():
        raise ValueError("Unknown field route")
    jobs = [
        (name, camera_steps(routes[name]["steps"], areas, views["camera_cells"]), areas)
        for name, areas in plan.items()
        if not args.only or name in args.only
    ]
    if not args.only:
        expected = [f"area{i:03}" for i in range(200)]
        if sorted(area for _, _, areas in jobs for area in areas) != expected:
            raise ValueError("Expected one matched scene per area")
        write_index(dest / "plan.json", plan)
    return jobs


def sweep(args, dest, jobs, modes):
    common = inputs(args)
    catalogs = {}
    keys = set()
    for mode in modes:
        with (
            tempfile.TemporaryDirectory(dir=dest) as work,
            ThreadPoolExecutor(3) as pool,
        ):
            edition = edition_for(mode)
            table = index_packs(args.root, edition, keys, Path(work)) if edition else {}
            if edition:
                catalog = edition_root(args.root, edition) / "packs/catalog.json"
                catalogs.setdefault(catalog, digest(Path(work) / "catalog.json"))
            tasks = [
                pool.submit(replay, args, common, mode, table, job) for job in jobs
            ]
            runs = 0
            try:
                for i, task in enumerate(tasks, 1):
                    runs += task.result()
                    if i % 20 == 0 or i == len(jobs):
                        print(
                            f"{mode} {i}/{len(jobs)} verified, {runs} rendered",
                            flush=True,
                        )
            finally:
                for task in tasks:
                    task.cancel()
            if mode == "plain":
                for name, _, _ in jobs:
                    keys.update(
                        json.loads((dest / name / "plain/keys.json").read_text())
                    )
    if common != inputs(args) or any(
        digest(path) != sha for path, sha in catalogs.items()
    ):
        raise ValueError(
            "Inputs changed during capture. Resume to refresh affected routes"
        )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=paths.studio_root())
    parser.add_argument(
        "--binary",
        type=Path,
        default=paths.binary(),
    )
    parser.add_argument("--disc", type=Path)
    parser.add_argument("--validation", type=Path)
    parser.add_argument("--input", type=Path)
    parser.add_argument("--seed", type=Path)
    parser.add_argument(
        "--discover",
        action="store_true",
        help="Reselect route timings from a previous validation/controls sweep",
    )
    parser.add_argument(
        "--only",
        nargs="+",
        help="Capture named routes without generating the full index",
    )
    parser.add_argument(
        "--modes",
        nargs="+",
        choices=MODES,
        help="Capture selected modes plus the shared MMPX control",
    )
    from . import field_checks

    field_checks.options(parser)
    args = parser.parse_args()
    field_checks.validate_options(parser, args)
    if args.test_pack is not None:
        try:
            field_checks.configure(args)
        except ValueError as exc:
            parser.error(str(exc))
    else:
        args.disc = paths.require_disc(parser, args.disc)
    if not args.input:
        args.input = ensure_route("fields", root=args.root)
    args.validation = args.validation or Path("build/validation")
    dest = args.validation / MATRIX
    dest.mkdir(parents=True, exist_ok=True)
    old = args.validation / "field4x"
    if args.seed is None:
        args.seed = (
            old if (old / "seed/saves/card1.mcr").is_file() else dest
        ) / "seed/saves"
        if not args.seed.exists():
            create_seed(args, dest / "seed")
    if not (args.seed / "card1.mcr").is_file():
        parser.error("Choose a camp save directory containing card1.mcr")
    if args.test_pack is not None:
        return field_checks.check(args)
    jobs = route_jobs(args, dest)
    modes = [m for m in MODES if not args.modes or m == "plain" or m in args.modes]
    sweep(args, dest, jobs, modes)
    if not args.only:
        rows = records(dest, jobs, modes)
        index = "index.json" if len(modes) == len(MODES) else "selection.json"
        write_index(dest / index, rows)
        print(len(rows), "areas", len(modes), "modes", index, flush=True)


if __name__ == "__main__":
    main()
