"""Capture the fresh USA title-to-battle route under isolated comparison settings."""

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from PIL import Image

from .. import paths
from ..project.mix import FAITHFUL_ITEMS, items_archive
from ..replay import SHOTS
from ..styles import edition_root
from .comparison import MODES, edition_for, settings
from .fields import digest, engine_inputs
from .frames import stage_group
from .routes import checked_report, ensure_route, route_error

MATRIX = "story-matrix"
TICKS = tuple(map(int, SHOTS.split(",")))
FRAMES = 62000


def capture(binary, disc, route, mode, packs, dest):
    with tempfile.TemporaryDirectory(dir=dest.parent) as tmp:
        work = Path(tmp).resolve()
        args = []
        for path in packs:
            try:
                os.link(path, work / path.name)
            except OSError:
                shutil.copyfile(path, work / path.name)
            args.extend(["--mod", path.stem])
        cmd = [
            binary,
            "--headless",
            "--fast-cd-load",
            *settings(mode),
            "--mods-dir",
            work,
            *args,
            "--input",
            route,
            "--frames",
            str(FRAMES),
            "--shot",
            SHOTS,
            "--out",
            dest,
            disc,
        ]
        env = dict(
            os.environ,
            XDG_CONFIG_HOME=str(work),
            XDG_CACHE_HOME=str(work),
            BOF3_SAVE_DIR=str(work / "saves"),
            SDL_VIDEO_DRIVER="offscreen",
            SDL_AUDIO_DRIVER="dummy",
        )
        subprocess.run(cmd, env=env, check=True, timeout=420)


def texture_packs(root, mode):
    edition = edition_for(mode)
    if edition is None:
        return {}
    folder = edition_root(root, edition) / "packs"
    packs = {}
    for row in json.loads((folder / "catalog.json").read_text())["packs"]:
        if not row["textures"]:
            continue
        path = folder / row["file"]
        if (
            path.parent != folder
            or path.suffix != ".pk4"
            or path in packs
            or digest(path) != row["sha256"]
        ):
            raise ValueError(f"Invalid story texture archive {path}")
        packs[path] = row["sha256"]
    if not packs:
        raise ValueError(f"No textures in {folder}")
    return packs


def validate(folder, mode, packs, reference=None):
    report = json.loads((folder / "report.json").read_text())
    log = (folder / "log.txt").read_text()
    failure = route_error(log, report)
    if (
        report["reason"] != "frames reached"
        or report["vblanks"] != FRAMES
        or report["status"] != 0
        or report["counts"]["no_native"]
        or report["counts"]["low_read_sites"]
        or failure
        or f"frames reached after {FRAMES} VBlanks" not in log
    ):
        counts = report["counts"]
        raise ValueError(
            f"Unfinished or invalid story run {folder.name} "
            f"({report['reason']}, {report['vblanks']} VBlanks, status {report['status']}, "
            f"{counts['no_native']} missing native calls, {counts['low_read_sites']} low reads) "
            f"{failure or log[-400:]}"
        )
    enabled = sorted(re.findall(r"mods\s+(\S+) enabled", log))
    if enabled != sorted(path.stem for path in packs) or (
        "Using replacement texture" in log
    ) != bool(edition_for(mode)):
        raise ValueError(f"Unexpected replacement state in {folder}")
    images = report["images"]
    if (
        len(images) != 30
        or not any("area029/" in row["image"] for row in images)
        or images[-1]["image"] != "emi/battle/batl_end/00"
        or (reference is not None and images != reference)
    ):
        raise ValueError(f"Story load trace diverged in {folder}")
    ticks = sorted(row["vblank"] for row in report["artifacts"]["shots"])
    if ticks != list(TICKS) or {p.name for p in folder.glob("shot-*.png")} != {
        f"shot-{tick}.png" for tick in TICKS
    }:
        raise ValueError(f"Unexpected story screenshots in {folder}")
    size = (320, 240) if mode == "original" else (1280, 960)
    for tick in TICKS:
        path = folder / f"shot-{tick}.png"
        with Image.open(path) as image:
            if image.size != size or not image.convert("RGB").getbbox():
                raise ValueError(f"Invalid story screenshot {path}")
    return images


def inputs(binary, disc, route):
    return {**engine_inputs(binary, disc), route.name: digest(route)}


def signature(files, mode, packs):
    return {
        "files": files,
        "settings": settings(mode),
        "shots": SHOTS,
        "frames": FRAMES,
        "textures": {path.name: value for path, value in packs.items()},
    }


def artifacts(folder):
    return {
        name: digest(folder / name)
        for name in ["log.txt", "report.json", *(f"shot-{tick}.png" for tick in TICKS)]
    }


def save_proof(folder, stamp):
    (folder / "proof.json").write_text(
        json.dumps({"inputs": stamp, "outputs": artifacts(folder)}, indent=2)
    )


def current(folder, stamp):
    try:
        proof = json.loads((folder / "proof.json").read_text())
        return proof["inputs"] == stamp and proof["outputs"] == artifacts(folder)
    except (FileNotFoundError, KeyError, json.JSONDecodeError):
        return False


def route_keys(dump, reference):
    """Allow only the complete reviewed 62000-frame USA texture inventory."""
    report = checked_report(dump / "log")
    keys = sorted(path.stem for path in (dump / "textures").glob("*.bin"))
    if (
        report["images"] != reference
        or report["vblanks"] != FRAMES
        or report["reason"] != "frames reached"
        or hashlib.sha256("\n".join(keys).encode()).hexdigest()
        != "b27a636c2b681a9da0b93d38f88eb14b3f2604bf33f1f89ac8a44bbae1cbf7ea"
    ):
        raise ValueError(f"Unverified story texture inventory {dump}")
    return set(keys)


def prior_packs(folder, packs, keys):
    """Ignore new packs only when every draw is absent from the matched route."""
    if not keys or not packs or not (folder / "proof.json").is_file():
        return packs
    previous = json.loads((folder / "proof.json").read_text())["inputs"]["textures"]
    selected = {p: h for p, h in packs.items() if p.name in previous}
    if len(selected) == len(packs):
        return packs
    catalog = next(iter(packs)).parent / "catalog.json"
    records = json.loads(catalog.read_text())["packs"]
    additions = {p.name for p in packs.keys() - selected.keys()}
    unused = {row["file"] for row in records if keys.isdisjoint(row["textures"])}
    return selected if additions <= unused else packs


def replay(args, binary, files, mode, reference=None, keys=None, *, addon=None):
    packs = texture_packs(args.root, mode)
    if addon:
        packs[items_archive(addon)] = digest(addon)
    stamp = signature(files, mode, packs)
    folder = args.validation / MATRIX / (addon.stem if addon else mode)
    previous = prior_packs(folder, packs, keys)
    if current(folder, signature(files, mode, previous)):
        images = validate(folder, mode, previous, reference)
        print(folder.name, "verified", flush=True)
        return images
    if folder.exists() and not (folder / "proof.json").is_file():
        raise ValueError(f"Unrecognized folder {folder}")
    with tempfile.TemporaryDirectory(dir=folder.parent) as tmp:
        staged = Path(tmp) / mode
        capture(binary, args.disc, args.input, mode, packs, staged)
        images = validate(staged, mode, packs, reference)
        save_proof(staged, stamp)
        backup = Path(tmp) / "previous"
        if folder.exists():
            folder.rename(backup)
        try:
            staged.rename(folder)
        except OSError:
            if backup.exists():
                backup.rename(folder)
            raise
    print(folder.name, "captured", flush=True)
    return images


def records(images, modes, *, ticks=TICKS):
    for tick in ticks:
        active = [r["image"] for r in images if r["vblank"] <= tick]
        area = next(
            (
                m[0]
                for image in reversed(active)
                if image not in ("emi/world00/area030/04", "emi/world00/area030/05")
                and (m := re.search(r"area\d{3}", image))
            ),
            "",
        )
        yield {
            "area": area,
            "tick": tick,
            "asset": active[-1],
            "shots": {mode: f"{mode}/shot-{tick}.png" for mode in modes},
        }


# Reviewed scene matches only. Enhanced VBlanks are local to their input
# route. The retail emulator counts completed frames, not controller ticks.
RETAIL = (
    ("story", "retail", 1000, 1046, "Title"),
    ("story", "retail", 1500, 1548, "New game"),
    ("story", "retail", 1850, 1786, "Configuration"),
    ("story", "retail", 3500, 3438, "Dauna dialogue"),
    ("story", "retail", 8000, 8250, "Dauna after first battle"),
    ("story", "village", 56100, 4400, "Items"),
    ("story", "village", 56700, 4624, "Equip"),
    ("story", "village", 57250, 4896, "Config"),
    ("story2", "retail", 6850, 6842, "Dauna before battle"),
    ("story2", "retail", 7000, 7128, "Attack"),
    ("story2", "retail", 7400, 7580, "Whelp Breath"),
    ("camp", "campitems", 1500, 1712, "Load card"),
    ("camp", "campitems", 2500, 2664, "Camp lantern"),
    ("camp", "campitems", 2700, 2904, "Party"),
    ("camp", "campitems", 2850, 3064, "Use an item"),
)


def retail_index():
    for route, script, tick, frame, name in RETAIL:
        row = {"shot": tick, "frame": frame, "name": name, "input": script}
        if route == "story":
            row["size"] = [320, 240]
            if script == "village":
                row["note"] = (
                    "Same party page, later save and clock, some differences in panel positions."
                )
            yield "matched", f"shot-{tick}.png", row
        else:
            row["file"] = f"{route}-{tick}.png"
            row["enhanced"] = f"toggles-work/{route}/shot-{tick}.png"
            yield "bonus", row["file"], row


def export_retail(source, destination):
    """Rebuild the 15 reviewed RGB references from native PS1 display bytes.

    Input is the USA disc running on psx-machine a7840eb with CPU rasterization,
    kernel stand-ins and no external BIOS or texture replacements. Record from
    retail-shot for 9000 frames. Hold Start for four frames every 90 from
    zero-based frame 900 through 2299, then Cross for four every 60 from
    2400 onwards. Replay village.txt for 6800 and campitems.txt for 3600
    using the same read-only test card.
    Capture every second frame from 400, every eighth for card-based routes.
    The original matches were manually reviewed after minimizing mean absolute
    RGB error on box-filtered 80×60 thumbnails. Disc loading timing differs.
    """
    fixtures = {
        "fixture.mcr": "faca0b8ccf7fa5854134413a44eca7a4ec60c3971673caa8d6d643c1d165f835",
        "village.txt": "3459fe3121d432d96af54eb04bc694877ffd777ed5ebaefc8d887e2ee95891ad",
        "campitems.txt": "51213b660a60ee417e90df4b5883260b80881e8006d343d9ac13427ba65a4fa6",
    }
    for name, expected in fixtures.items():
        if digest(source / name) != expected:
            raise ValueError(f"Different retail recording input {name}")
    checksum = hashlib.sha256()
    groups = {"matched": [], "bonus": []}
    if destination.exists():
        raise FileExistsError(destination)
    destination.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=destination.parent) as work:
        stage = Path(work) / "retail"
        for group in groups:
            (stage / group).mkdir(parents=True)
        for group, name, row in retail_index():
            path = source / row["input"] / f"{row['frame']}-320x240.rgba"
            pixels = path.read_bytes()
            checksum.update(pixels)
            Image.frombytes("RGBA", (320, 240), pixels).convert("RGB").save(
                stage / group / name
            )
            groups[group].append(row)
        if (
            checksum.hexdigest()
            != "9047358144dfed6fa3f557bc2c9a566b10fd4e75532af1be58f4cd439595c80e"
        ):
            raise ValueError(
                "Retail frame content differs from the reviewed references"
            )
        for group, rows in groups.items():
            (stage / group / "index.json").write_text(json.dumps(rows, indent=2))
        stage.rename(destination)


def bonus_rows(root, validation):
    """Keep the seven distinct camp and battle pairs out of the story tick map."""
    source = validation / "original/bonus"
    if not (source / "index.json").is_file():
        return
    matches = json.loads((source / "index.json").read_text())
    if matches != [row for kind, _, row in retail_index() if kind == "bonus"]:
        raise ValueError("Different bonus retail route or tick")
    dest = root / "scenes/disc-extra"
    dest.mkdir(parents=True, exist_ok=True)
    for match in matches:
        path = validation / match["enhanced"]
        tick = match["shot"]
        report = checked_report(path.parent)
        if report["reason"] != "frames reached" or tick not in [
            r["vblank"] for r in report["artifacts"]["shots"]
        ]:
            raise ValueError(f"Missing Enhanced reference {path}")
        area = next(records(report["images"], (), ticks=(tick,)))["area"]
        before, after = f"a-{tick}", f"b-{tick}"
        sources = {before: path, after: source / match["file"]}
        metrics = stage_group(dest, tick, sources, before, {after})
        asset = f"{match['name']} · {path.parent.name} · retail frame {match['frame']} · scene match only, timing differs."
        yield [
            "disc-extra",
            area,
            tick,
            asset,
            *metrics[after],
            f"scenes/disc-extra/{before}.png",
            f"scenes/disc-extra/{after}.png",
        ]


def story_rows(root, validation, *, selection=False):
    """Use a nearest-enlarged 1× reference, falling back to older MMPX-only sets."""
    matrix = validation / MATRIX
    index = "selection.json" if selection else "index.json"
    rows = json.loads((matrix / index).read_text())
    retail = validation / "original/matched"
    disc = {}
    if (retail / "index.json").is_file():
        verified = {
            row["shot"]: row for kind, _, row in retail_index() if kind == "matched"
        }
        for match in json.loads((retail / "index.json").read_text()):
            tick = match["shot"]
            if tick in disc or match != verified.get(tick):
                raise ValueError(f"Unverified retail scene at {tick}")
            disc[tick] = match
    dest = root / "scenes/story"
    dest.mkdir(parents=True, exist_ok=True)
    checked_folders = set()
    for row in rows:
        tick = row["tick"]
        modes = row["shots"]
        if not isinstance(tick, int) or set(modes).difference(MODES):
            raise ValueError(f"Unknown story comparison at {tick}")
        baseline = "original" if "original" in modes else "plain"
        control = f"{baseline}-{tick}"
        shots = {
            ("sharp" if mode == "faithful" else mode): matrix / path
            for mode, path in modes.items()
        }
        for shot in shots.values():
            if (
                shot.parent not in checked_folders
                and (shot.parent / "report.json").is_file()
            ):
                checked_report(shot.parent)
                checked_folders.add(shot.parent)
        if tick in disc:
            shots["disc"] = retail / f"shot-{tick}.png"
        sources = {f"{label}-{tick}": path for label, path in shots.items()}
        native = {f"original-{tick}", f"disc-{tick}"}
        measurements = stage_group(dest, tick, sources, control, native)
        labels = [label for label in shots if label != baseline]
        if baseline == "original":
            labels.insert(0, baseline)
        for label in labels:
            asset = row["asset"]
            if label == "disc":
                match = disc[tick]
                asset = f"{match['name']} · retail frame {match['frame']} · scene match only, timing differs. {match.get('note', '')}".strip()
            yield [
                label,
                row["area"],
                tick,
                asset,
                *measurements[f"{label}-{tick}"],
                f"scenes/story/{control}.png",
                f"scenes/story/{label}-{tick}.png",
            ]

    yield from bonus_rows(root, validation)


def run(args):
    matrix = args.validation / MATRIX
    matrix.mkdir(parents=True, exist_ok=True)
    modes = [m for m in MODES if not args.modes or m == "plain" or m in args.modes]
    engines = {
        mode: args.coverage_binary
        if args.coverage_binary and edition_for(mode) in {"revamp", "rework"}
        else args.binary
        for mode in modes
    }
    files = {
        binary: inputs(binary, args.disc, args.input)
        for binary in set(engines.values())
    }
    reference = replay(args, args.binary, files[args.binary], "plain")

    keys = route_keys(args.route_dump, reference) if args.route_dump else None

    def capture_mode(mode):
        binary = engines[mode]
        replay(args, binary, files[binary], mode, reference, keys)

    with ThreadPoolExecutor(args.workers) as pool:
        list(pool.map(capture_mode, modes[1:]))
    if args.items:
        binary = args.coverage_binary or args.binary
        replay(
            args,
            binary,
            inputs(binary, args.disc, args.input),
            "revamp",
            reference,
            addon=args.root / "addons" / f"{FAITHFUL_ITEMS}.pk4",
        )
    name = "index.json" if len(modes) == len(MODES) else "selection.json"
    with tempfile.TemporaryDirectory(dir=matrix) as work:
        staged = Path(work) / name
        staged.write_text(json.dumps(list(records(reference, modes)), indent=2))
        staged.replace(matrix / name)
    print(len(modes), "modes", len(TICKS), "frames each", matrix / name, flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=paths.studio_root())
    parser.add_argument(
        "--binary",
        type=Path,
        default=paths.binary(),
    )
    parser.add_argument(
        "--coverage-binary",
        type=Path,
        help="Use a separate renderer for Revamp and Rework including their lit variants",
    )
    parser.add_argument(
        "--route-dump",
        type=Path,
        help="Use a matching full draw dump to skip newly added packs unused on this route",
    )
    parser.add_argument("--disc", type=Path)
    parser.add_argument("--validation", type=Path, default=Path("build/validation"))
    parser.add_argument("--input", type=Path)
    parser.add_argument(
        "--modes",
        nargs="+",
        choices=MODES,
        help="Capture a subset plus the MMPX control",
    )
    parser.add_argument("--workers", type=int, choices=(1, 2), default=2)
    parser.add_argument(
        "--items",
        action="store_true",
        help="Also replay Revamp with faithful inventory art in menus and combat",
    )
    parser.add_argument(
        "--export-retail",
        type=Path,
        metavar="FRESH_DIRECTORY",
        help="Rebuild the 8 story and 7 bonus retail references from validation/original only",
    )
    args = parser.parse_args()
    if args.export_retail:
        export_retail(args.validation / "original", args.export_retail)
        return
    args.input = args.input or ensure_route("yraall-party-shop-battle")
    args.disc = paths.require_disc(parser, args.disc)
    run(args)


if __name__ == "__main__":
    main()
