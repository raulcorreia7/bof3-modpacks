"""Capture Enhanced's BMAGIC render keys from the real USA cast fixtures.

Run python -m studio spell_draws ROOT OUTPUT --binary PATH after studio.rendering.casts.
Use a fresh output and --reuse PREVIOUS_OUTPUT to add new direct replays. The
spells/ directory is a raw input for studio.extend. Index aliases describe
dispatch groups, never extra replays. Use --casts DIR for a studio.rendering.casts
--direct output with individual action proofs. No input pack is mounted.
"""

import argparse
import hashlib
import json
import os
import re
import subprocess
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np

from faithful import capture_info

from .. import paths
from ..sources import dimensions
from ..styles import EDITION_INFO, installed
from . import casts, spell_survey, spells
from .fields import digest, engine_inputs
from .routes import route_error

VRAM_FIELDS = ("page_x", "page_y", "bpp", "clut")
REPLAY_FIELDS = ("id", "proof", "loaded", "tick", "archive", "selection")


def read(path):
    return json.loads(path.read_bytes())


def replay(args, row, folder, end, *, audio=None):
    route, mods, _ = casts.setup_battle(args, row["id"], folder)
    command = [
        args.binary,
        "--headless",
        "--fast-cd-load",
        "--internal-res",
        "2",
        "--set",
        "video.texture_scale=4x",
        "--set",
        "video.texture_policy=all",
        "--mods-dir",
        mods,
        "--mod",
        "cast",
        "--input",
        route,
        "--frames",
        str(end),
        "--shot",
        str(min(end - 1, row["tick"])),
        "--out",
        folder,
        "--dump-textures",
        folder / "dump",
        *(["--audio-out", audio] if audio else []),
        args.disc,
    ]
    env = dict(
        os.environ,
        XDG_CONFIG_HOME=str(folder),
        BOF3_SAVE_DIR=str(folder / "saves"),
        SDL_VIDEO_DRIVER="offscreen",
        SDL_AUDIO_DRIVER="dummy",
    )
    subprocess.run(command, env=env, check=True, timeout=180)


def verify(row, folder):
    report = read(folder / "report.json")
    log = (folder / "log.txt").read_text()
    ability = row["id"]
    enemy = casts.ENEMIES.get(ability)
    if enemy and any(
        line.endswith("pack=cast " + enemy.proof) for line in log.splitlines()
    ):
        report["proof"] = enemy.proof
    if "proof" in row:
        proof = report.get("proof") if enemy else casts.action_proof(log, ability)
        if not proof or proof != row["proof"]:
            raise ValueError(f"Unverified ability event for cast {ability}")
    loaded = casts.archive_tick(report, row["archive"], ability in casts.FIELD, enemy)
    if (
        loaded != row["loaded"]
        or report["status"]
        or report["counts"]["no_native"]
        or report["counts"]["low_read_sites"]
        or route_error(log, report)
        or set(re.findall(r"mods\s+(\S+) enabled", log)) != {"cast"}
        or "Using replacement texture" in log
        or not any((folder / "dump").glob("*.bin"))
    ):
        raise ValueError(f"Unverified replay for cast {ability} (loaded {loaded})")
    return report


def palette_page(page, slots, bpp, clut):
    """Expand the actual EMI sector order and CLUT. STP is changed by battle code."""
    x, y = 16 * (clut & 63), clut >> 6
    palette = next((e for e in slots if spells.PALETTES.get(e.address) == y), None)
    if palette is None or bpp not in (0, 1):
        return None
    depth = 4 << bpp
    colors = np.frombuffer(palette.data, "<u2")[x : x + (1 << depth)]
    if len(colors) != 1 << depth:
        return None
    count = 16 // depth
    shifts = np.arange(count, dtype=np.uint16) * depth
    indices = ((page[:, :, None] >> shifts) & ((1 << depth) - 1)).reshape(len(page), -1)
    return palette.slot, colors[indices] & 0x7FFF


def locate(raw, meta, page, owner):
    """Find a whole, row-aligned RGB555 rectangle, never just a palette match.

    A dump has the page base but no UV origin. Limit the search to this 256
    texel window. Match every RGB value against owned EMI sectors, preserving
    the exact runtime STP bytes separately. Repeating patterns can have more
    than one origin, so report one verified placement rather than a unique UV.
    """
    h, w = meta["height"], meta["width"]
    data = np.frombuffer(raw, "<u4").reshape(h, w)
    rgb = ((data >> 3 & 31) | (data >> 6 & 992) | (data >> 9 & 31744)).astype("<u2")
    if not rgb.any():
        return None
    count = 4 >> meta["bpp"]
    left = (meta["page_x"] - 832) * count
    window = page[:, left : left + 256]
    if w > window.shape[1] or h > len(window):
        return None
    line = int(np.count_nonzero(rgb, axis=1).argmax())
    needle = rgb[line].tobytes()
    haystack = window.tobytes()
    offset = -1
    while (offset := haystack.find(needle, offset + 1)) >= 0:
        if offset % 2:
            continue
        row, u = divmod(offset // 2, window.shape[1])
        v = row - line
        if v < 0 or not np.array_equal(window[v : v + h, u : u + w], rgb):
            continue
        slots = np.unique(
            owner[v : v + h, (left + u) // count : (left + u + w - 1) // count + 1]
        )
        if slots[0]:
            return {"exampleUV": [u, v], "slots": (slots - 1).tolist()}
    return None


def matches(slots, folder):
    if not any(e.kind == 3 for e in slots):
        return
    page, owner = spell_survey.page_layout(slots)
    pages = {}
    for path in sorted(folder.glob("*.json")):
        meta = read(path)
        if meta["page_y"] != 256 or meta["page_x"] not in (832, 896):
            continue
        key = meta["bpp"], meta["clut"]
        if key not in pages:
            pages[key] = palette_page(page, slots, *key)
        if pages[key] is None:
            continue
        palette, colors = pages[key]
        path = path.with_suffix(".bin")
        raw = path.read_bytes()
        placement = locate(raw, meta, colors, owner)
        if placement:
            capture_info(path)
            yield meta, raw, {**placement, "paletteSlot": palette}


def inspect(row, archive, folder, end):
    slots = list(spells.entries(archive))
    draws = {}
    refs = {}
    for meta, raw, placement in matches(slots, folder / "dump"):
        key = meta["id"]
        draws[key] = (meta, raw)
        refs[key] = {
            **placement,
            **{k: meta[k] for k in VRAM_FIELDS},
        }
    status = "matched" if draws else "unmatched"
    if not any(e.kind == 3 for e in slots):
        status = "no-upload"
    return {
        **row,
        "through": end,
        "archiveSha256": digest(archive),
        "status": status,
        "draws": refs,
    }, draws


def last_frame(row, events):
    # A --dump-textures directory is cumulative and the final VBlank is
    # inclusive. Never let a following load on that frame enter this cast.
    through = spell_survey.through_tick(row, events)
    if any(
        e["vblank"] == through and e["image"].startswith("emi/bmagic/") for e in events
    ):
        through -= 1
    return through


def capture(args, row):
    archive = args.root / "work/t1-extracted/disc" / row["archive"]
    end = spell_survey.through_tick(row, [])
    # The still replay often already tells us when the following action starts.
    prior = casts.evidence(args, row["id"]) / "result.json"
    if prior.is_file():
        end = last_frame(row, read(prior)["images"])
    while True:
        with tempfile.TemporaryDirectory(dir=args.output.parent) as temp:
            folder = Path(temp)
            replay(args, row, folder, end)
            report = verify(row, folder)
            if report["vblanks"] != end:
                raise ValueError(f"Incomplete replay for {row['id']}")
            cutoff = last_frame(row, report["images"])
            if cutoff < end:
                end = cutoff
                continue
            return inspect(row, archive, folder, end)


def publish(output, results, existing, inputs):
    records = {}
    rows = []
    sources = output / "spells"
    sources.mkdir(parents=True)
    for row, draws in results:
        rows.append(row)
        for key, (meta, raw) in draws.items():
            sha = hashlib.sha256(raw).hexdigest()
            if key in existing and existing[key]["source_sha256"] != sha:
                raise ValueError(f"Inconsistent original {key}")
            if key not in records:
                records[key] = {
                    "sha256": sha,
                    "owner": existing.get(key, {}).get("pack", "spells"),
                    "stpPixels": raw[3::4].count(255),
                    "casts": [],
                }
                (sources / (key + ".bin")).write_bytes(raw)
                (sources / (key + ".json")).write_text(json.dumps(meta) + "\n")
            if records[key]["sha256"] != sha:
                raise ValueError(f"Conflicting captures for {key}")
            records[key]["casts"].append(row["id"])
    counts = {
        "replayed": len(rows),
        "matched": sum(bool(r["draws"]) for r in rows),
        "total": len(records),
        "new": len(records.keys() - existing.keys()),
    }
    index = {
        "version": 1,
        "inputs": inputs,
        "counts": counts,
        "casts": rows,
        "draws": records,
    }
    (output / "index.json").write_text(
        json.dumps(index, indent=2, ensure_ascii=False) + "\n"
    )
    return counts


def reuse(root, previous_root, previous, row):
    archive = root / "work/t1-extracted/disc" / row["archive"]
    if digest(archive) != previous["archiveSha256"] or any(
        previous.get(k) != row.get(k) for k in REPLAY_FIELDS
    ):
        raise ValueError(f"Changed cast fixture {row['id']}, recapture without --reuse")
    draws = {}
    for key in previous["draws"]:
        if not re.fullmatch(r"\d+x\d+-[a-f0-9]{16}", key):
            raise ValueError("Invalid cached key")
        path = previous_root / "spells" / (key + ".bin")
        meta = capture_info(path)
        # One raw key may have different CLUT addresses in different casts.
        meta.update({k: previous["draws"][key][k] for k in VRAM_FIELDS})
        draws[key] = meta, path.read_bytes()
    return {**previous, **row}, draws


def build(args):
    fixtures = args.casts or args.validation / "casts"
    rows = read(fixtures / "index.json")["casts"]
    if args.ids:
        rows = [r for r in rows if r["id"] in args.ids]
        if {r["id"] for r in rows} != set(args.ids):
            raise ValueError("Choose direct replay IDs from casts/index.json")
    if len({r["id"] for r in rows}) != len(rows):
        raise ValueError("Duplicate cast replay ID")
    if args.output.exists():
        raise FileExistsError("Choose a fresh output directory")
    args.work = fixtures / "evidence"
    args.direct = any("proof" in r for r in rows)
    inputs = engine_inputs(args.binary, args.disc)
    inputs["route.txt"] = digest(args.work / "route.txt")
    inputs["casts.py"] = digest(Path(casts.__file__))
    if args.direct:
        inputs["cast_windows.json"] = digest(paths.STUDIO_DIR / "cast_windows.json")
    saves = (
        args.work / "field-seed"
        if args.direct
        else args.validation / "field4x/seed/saves"
    )
    inputs.update({p.name: digest(p) for p in sorted(saves.glob("*.mcr"))})
    old = {}
    if args.reuse:
        prior = read(args.reuse / "index.json")
        if prior["version"] != 1 or prior["inputs"] != inputs:
            raise ValueError("Changed inputs, recapture without --reuse")
        old = {r["id"]: r for r in prior["casts"]}
    args.output.parent.mkdir(exist_ok=True, parents=True)
    existing = {r["id"]: r for r in read(args.root / "originals/textures.json")}

    def run(row):
        previous = old.get(row["id"])
        if previous and any(previous.get(k) != row.get(k) for k in REPLAY_FIELDS):
            previous = None
        result = (
            reuse(args.root, args.reuse, previous, row)
            if previous
            else capture(args, row)
        )
        print(row["id"], row["name"], result[0]["status"], len(result[1]), flush=True)
        return result

    with tempfile.TemporaryDirectory(dir=args.output.parent) as tmp:
        stage = Path(tmp) / "sources"
        with ThreadPoolExecutor(args.jobs) as pool:
            counts = publish(stage, pool.map(run, rows), existing, inputs)
        stage.rename(args.output)
    return counts


def _bank(ref):
    slots = tuple(ref["slots"])
    uv = ref["exampleUV"]
    if (
        not slots
        or len(uv) != 2
        or not all(
            type(v) is int and 0 <= v < 256 for v in (*slots, ref["paletteSlot"], *uv)
        )
        or ref["bpp"] not in (0, 1)
        or ref["page_x"] not in (832, 896)
        or ref["page_y"] != 256
        or ref["clut"] >> 6 not in spells.PALETTES.values()
    ):
        raise ValueError("Invalid BMAGIC placement")
    return (
        slots,
        ref["paletteSlot"],
        ref["clut"],
        ref["bpp"],
        ref["page_x"],
        ref["page_y"],
    )


def _area(draw):
    return -(draw["width"] * draw["height"]), draw["key"]


def _draw_banks(grouped):
    banks = []
    for (slots, palette, clut, bpp, x, y), items in sorted(grouped.items()):
        banks.append(
            {
                "slot": slots[0],
                "slots": list(slots),
                "paletteSlot": palette,
                "clut": [16 * (clut & 63), clut >> 6],
                "depth": 4 << bpp,
                "page": [x, y],
                "draws": sorted(items, key=_area),
            }
        )
    banks.sort(key=lambda bank: _area(bank["draws"][0]))
    return banks


def public_draws(index, originals, editions=()):
    """Project validated render keys into an allow-listed, path-free browser index.

    UV is an example of a complete source match, not a unique origin. The
    first entry of each bank is its largest draw. Banks use that same order.
    """
    if index["version"] != 1:
        raise ValueError("Unsupported spell draw index")
    images = {}
    for key, source in index["draws"].items():
        width, height = dimensions(key)
        owner = originals.get(key)
        if (
            not owner
            or type(source["stpPixels"]) is not int
            or not 0 <= source["stpPixels"] <= width * height
            or source["sha256"] != owner["source_sha256"]
            or (width, height) != (owner["width"], owner["height"])
            or not re.fullmatch(r"faithful-[a-z0-9-]+", owner["pack"])
        ):
            raise ValueError(f"Missing or inconsistent spell original {key}")
        images[key] = {
            "key": key,
            "pack": owner["pack"],
            "width": width,
            "height": height,
            "stp": source["stpPixels"],
        }

    casts_by_id = {}
    seen = set()
    for row in index["casts"]:
        ability = str(int(row["id"]))
        grouped = {}
        for key, ref in row["draws"].items():
            if key not in images or row["id"] not in index["draws"][key]["casts"]:
                raise ValueError(f"Invalid draw association for {ability}: {key}")
            seen.add(key)
            grouped.setdefault(_bank(ref), []).append(
                {**images[key], "uv": ref["exampleUV"]}
            )
        banks = _draw_banks(grouped)
        if ability in casts_by_id or row["status"] not in (
            ("matched",) if banks else ("unmatched", "no-upload")
        ):
            raise ValueError(f"Invalid spell cast {ability}")
        casts_by_id[ability] = {"status": row["status"], "banks": banks}
    if seen != images.keys():
        raise ValueError("Unreferenced spell draws")
    counts = {
        "replayed": len(casts_by_id),
        "matched": sum(bool(r["banks"]) for r in casts_by_id.values()),
        "total": len(images),
    }
    return {
        "version": 1,
        "counts": counts,
        "editions": [{"id": e, "label": EDITION_INFO[e]["label"]} for e in editions],
        "casts": casts_by_id,
    }


def same_replay(previous, current):
    try:
        prior = json.loads(previous)
    except (ValueError, UnicodeError):
        return False
    return (
        isinstance(prior, dict)
        and isinstance(prior.get("inputs"), dict)
        and isinstance(current.get("inputs"), dict)
        and {**prior, "inputs": current["inputs"]} == current
    )


def install(root, source):
    """Bind the private replay evidence to installed originals without duplicating pixels."""
    private = (source / "index.json").read_bytes()
    index = json.loads(private)
    originals = {
        r["id"]: r
        for r in read(root / "originals/textures.json")
        if r["id"] in index["draws"]
    }
    public = public_draws(index, originals, installed(root))
    payload = json.dumps(public, separators=(",", ":")).encode()
    evidence = root / "work/spell-draws/index.json"
    files = {
        evidence: private,
        root / "spells/draws.json": payload + b"\n",
    }
    pending = []
    for path, data in files.items():
        if path.is_symlink() or not path.resolve().is_relative_to(root.resolve()):
            raise FileExistsError(f"Refusing to overwrite {path}")
        if path.exists():
            if not path.is_file():
                raise FileExistsError(path)
            previous = path.read_bytes()
            if previous == data:
                continue
            # A new Enhanced build may reproduce exactly the same observed draws.
            # Only the private input stamp may change in a repeated installation.
            if path != evidence or not same_replay(previous, index):
                raise FileExistsError(f"Refusing to overwrite {path}")
        pending.append(path)
    if pending:
        from ..project.regroup import publish as commit_files

        with tempfile.TemporaryDirectory(dir=root) as temp:
            stage = Path(temp)
            for path in pending:
                staged = stage / path.relative_to(root)
                path.parent.mkdir(parents=True, exist_ok=True)
                staged.parent.mkdir(parents=True, exist_ok=True)
                staged.write_bytes(files[path])
            commit_files(root, stage, pending, ())
    return public["counts"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--validation", type=Path, default=Path("build/validation"))
    parser.add_argument(
        "--casts", type=Path, help="Override the casts index and evidence directory"
    )
    parser.add_argument("--binary", type=Path, default=paths.binary())
    parser.add_argument("--disc", type=Path)
    parser.add_argument("--jobs", type=int, choices=(1, 2), default=2)
    parser.add_argument("--ids", nargs="+", type=int)
    parser.add_argument("--reuse", type=Path)
    args = parser.parse_args()
    args.binary = args.binary.resolve()
    args.disc = paths.require_disc(parser, args.disc).resolve()
    args.output = args.output.resolve()
    args.validation = args.validation.resolve()
    if args.casts:
        args.casts = args.casts.resolve()
    print(build(args))


if __name__ == "__main__":
    main()
