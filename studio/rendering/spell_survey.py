"""Reproduce the USA spell UV and CLUT survey in disposable Enhanced builds."""

import argparse
import hashlib
import json
import os
import shlex
import shutil
import subprocess
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np

from .. import paths
from . import casts, clips, spells
from .routes import route_error


def observer(build, work, *, timing=False, draw_stream=False):
    """Relink a single instrumented translation unit without modifying the engine."""
    commands = json.loads((build / "compile_commands.json").read_text())
    (unit,) = (c for c in commands if c["file"].endswith("/gpu_sdl3_draw.cpp"))
    source = Path(unit["file"])
    code = source.read_text()
    anchor = "    TrackFlashPrimitive(verts, n_verts, is_textured, box);"
    if code.count(anchor) != 1 or code.count("void AppendVertices(") != 1:
        raise ValueError("Unrecognized Enhanced GPU submission path")
    if draw_stream:
        # Inspect the final texture runs. The cache may reuse a larger region
        # than the UV bounds of the submitted primitive.
        # A sampled-page readback can submit the active command buffer. No
        # draw may use that command again before the batch resets.
        flush = "        RecordFlushStats();"
        if code.count(flush) != 1:
            raise ValueError("Unrecognized Enhanced GPU flush path")
        code = '#include "base/hash.h"\n' + code.replace(
            "void AppendVertices(", '#include "draw_stream.inc"\nvoid AppendVertices('
        ).replace(
            flush,
            "        frontend::gpu_detail::ObserveStream(draw_upscaled);\n" + flush,
        )
    else:
        code = code.replace(
            "void AppendVertices(", '#include "spell_trace.inc"\nvoid AppendVertices('
        ).replace(
            anchor,
            "    if (is_textured && n_verts) ObserveSpellDraw(verts[0], is_semi);\n"
            + anchor,
        )
    objects = []
    if timing:
        (game,) = (c for c in commands if c["file"].endswith("/qol/auto_battle.cpp"))
        flags = shlex.split(game["command"])
        timer = work / "timing.o"
        helper = paths.STUDIO_DIR / "spell_timing.cpp"
        subprocess.run(
            [*flags[: flags.index("-o")], "-c", helper, "-o", timer],
            cwd=work,
            check=True,
        )
        objects.append(timer)
        code = 'extern "C" void ObserveActionTick(unsigned);\n' + code.replace(
            anchor,
            "    ObserveActionTick(static_cast<unsigned>(CurrentVideoTick()));\n"
            + anchor,
        )
    probe = work / "observer.cpp"
    probe.write_text("#include <cstdlib>\n" + code)
    flags = shlex.split(unit["command"])
    obj = work / "observer.o"
    command = flags[: flags.index("-o")] + [
        "-I",
        source.parent,
        "-I",
        paths.STUDIO_DIR,
        "-c",
        probe,
        "-o",
        obj,
    ]
    subprocess.run(command, cwd=work, check=True)

    rules = subprocess.check_output(
        ["ninja", "-t", "commands", "bin/bof3-enhanced"], cwd=build, text=True
    )
    link = shlex.split(rules.splitlines()[-1])
    if link[:2] != [":", "&&"] or link[-2:] != ["&&", ":"]:
        raise ValueError("Expected the Linux CMake/Ninja link command")
    link = [
        s for s in link[2:-2] if not s.startswith(("-Wl,-Map", "-Wl,--dependency-file"))
    ]
    i = link.index("-o")
    if link[i + 1] != "bin/bof3-enhanced":
        raise ValueError("Unexpected Enhanced binary target")
    binary = work / "bof3-enhanced"
    link[i : i + 2] = [obj, *objects, "-o", binary]
    subprocess.run(link, cwd=build, check=True)
    shutil.copyfile(build / "bin/game.so", work / "game.so")
    return binary


def through_tick(cast, events):
    """Stop when the next action takes over the same texture pages."""
    # Chill starts revealing the second sheet one line before the clip ends.
    # Include the following 32 VBlanks to observe the full eight-line strip.
    end = clips.window(cast).stop + 2
    if cast["id"] == 67 and "proof" not in cast:
        end += 32
    for event in events:
        if (
            event["image"].startswith("emi/bmagic/")
            and event["vblank"] > cast["loaded"]
        ):
            return min(end, event["vblank"])
    return end


def capture(args, cast, folder, *, duration=None):
    ability = cast["id"]
    route, mods, _ = casts.setup_battle(args, ability, folder)
    end = cast["loaded"] + duration if duration else through_tick(cast, [])
    tick = cast["tick"]
    path = folder / "observed.bin"
    env = dict(
        os.environ,
        XDG_CONFIG_HOME=str(folder),
        XDG_CACHE_HOME=str(folder),
        BOF3_SAVE_DIR=str(folder / "saves"),
        SDL_VIDEO_DRIVER="offscreen",
        SDL_AUDIO_DRIVER="dummy",
        BOF3_SPELL_TRACE=str(path),
        BOF3_SPELL_BEGIN=str(cast["loaded"]),
        BOF3_TIMING_MODULE=str(args.binary.with_name("game.so")),
        BOF3_ACTION_TRACE=str(folder / "actions.txt"),
    )
    command = [
        args.binary,
        "--headless",
        "--fast-cd-load",
        *casts.settings("original"),
        "--mods-dir",
        mods,
        "--mod",
        "cast",
        "--input",
        route,
        "--frames",
        str(end),
        "--shot",
        str(tick),
        "--out",
        folder,
        args.disc,
    ]
    subprocess.run(command, env=env, timeout=120, check=True)
    report = json.loads((folder / "report.json").read_text())
    enemy = casts.ENEMIES.get(ability)
    log = (folder / "log.txt").read_text()
    if enemy and any(
        line.endswith("pack=cast " + enemy.proof) for line in log.splitlines()
    ):
        report["proof"] = enemy.proof
    if "proof" in cast:
        proof = report.get("proof") if enemy else casts.action_proof(log, ability)
        if proof != cast["proof"]:
            raise ValueError(f"Unverified ability event for cast {ability}")
    loaded = casts.archive_tick(report, cast["archive"], ability in casts.FIELD, enemy)
    shot = folder / f"shot-{tick}.png"
    reference = args.validation / "casts" / cast["path"]
    if (
        loaded != cast["loaded"]
        or report["status"]
        or report["counts"]["no_native"]
        or report["counts"]["low_read_sites"]
        or route_error(log, report)
        or report["vblanks"] != end
        or shot.read_bytes() != reference.read_bytes()
    ):
        raise ValueError(f"Unmatched cast or changed reference frame for {ability}")
    return path, end if duration else through_tick(cast, report["images"])


def page_layout(entries):
    """Reassemble 32×32-word sectors in upload order, including overwritten pages."""
    page = np.zeros((256, 128), "<u2")
    owner = np.zeros_like(page)
    for entry in entries:
        if entry.kind != 3:
            continue
        x = (entry.address >> 24 & 63) * 32 - 832
        y = (entry.address >> 16 & 31) * 32 - 256
        columns = entry.address >> 8 & 63
        sectors = np.frombuffer(entry.data, "<u2").reshape(-1, columns, 32, 32)
        data = sectors.transpose(0, 2, 1, 3).reshape(-1, columns * 32)
        height, width = data.shape
        if x < 0 or y < 0 or x + width > 128 or y + height > 256:
            raise ValueError("Spell upload outside the observed pages")
        page[y : y + height, x : x + width] = data
        owner[y : y + height, x : x + width] = entry.slot + 1
    return page, owner


def rectangles(mask):
    """Coalesce identical runs on consecutive rows without filling any gaps."""
    previous = {}
    output = []
    for y, row in enumerate(mask):
        ends = np.flatnonzero(np.diff(np.r_[False, row, False]))
        for x, end in ends.reshape(-1, 2).tolist():
            last = previous.get((x, end))
            if last and last[1] + last[3] == y:
                last[3] += 1
                continue
            rect = [x, y, end - x, 1]
            previous[x, end] = rect
            output.append(rect)
    return output


def draw_mask(rows, depth):
    ppw = 16 // depth
    mask = np.zeros((256, 128 * ppw), dtype=bool)
    bounds = np.unique(rows[:, [1, 5, 6, 7, 8]], axis=0).tolist()
    for page, u0, v0, u1, v1 in bounds:
        if page & 1024:  # sprite endpoint is exclusive, including mirrored cells
            if page & 2048:
                u0 += 1
            else:
                u1 -= 1
            v1 -= 1
        x = ((page & 15) * 64 - 832) * ppw + np.arange(u0, u1 + 1) % 256
        x = x[(x >= 0) & (x < mask.shape[1])]
        mask[np.ix_(np.arange(v0, v1 + 1) % 256, x)] = True
    return mask


def sample(rows, slots, owner, texture):
    depth = texture["depth"]
    clut = int(rows[0, 2])
    x, y = 16 * (clut & 63), clut >> 6
    palette = slots[texture["palette_slot"]]
    if spells.PALETTES[palette.address] != y:
        return None
    data = rows[:, 9 : 9 + (1 << depth)]
    archive = np.frombuffer(palette.data, "<u2")[x : x + (1 << depth)]
    if not np.all(data == data[0]) or not np.array_equal(
        data[0] & 32767, archive & 32767
    ):
        raise ValueError("Unexpected runtime palette change")
    if np.any(rows[:, 3]):
        raise ValueError("Texture window requires an explicit coordinate transform")
    mask = draw_mask(rows, depth)
    slot = texture["slot"]
    mask &= np.repeat(owner == slot + 1, 16 // depth, axis=1)
    indices = spells.pixels(slots[slot])
    left, top = texture["position"]
    left, top = (left - 832) * (16 // depth), top - 256
    mask = mask[top : top + indices.shape[0], left : left + indices.shape[1]]
    used = np.unique(indices[mask])
    if not data[0, used].any():
        return None
    blends = ("half", "add", "subtract", "quarter", "opaque")
    modes = np.where(rows[:, 4], (rows[:, 1] >> 5) & 3, 4)
    result = {
        "slot": slot,
        "clut": [x, y],
        "ticks": [int(rows[:, 0].min()), int(rows[:, 0].max())],
        "draws": len(rows),
        "blend": sorted(blends[i] for i in np.unique(modes)),
        "regions": rectangles(mask),
    }
    for key, changed in (
        ("clear", (data[0] == 0) & (archive != 0)),
        ("black", (data[0] != 0) & (archive == 0)),
    ):
        if changed[used].any():
            result[key] = used[changed[used]].tolist()
    return result


def survey(trace, slots, textures, through):
    words = np.fromfile(trace, "<u2")
    if not words.size:
        return []
    page, owner = page_layout(slots)
    live = words[: page.size].reshape(page.shape)
    if not np.array_equal(live[owner > 0], page[owner > 0]):
        raise ValueError("Source sector order differs from live VRAM")
    draws = words[page.size :].reshape(-1, 9 + 256)
    draws = draws[draws[:, 0] < through]
    depths = np.where(draws[:, 1] & 128, 8, 4)
    samples = []
    for texture in textures:
        rows = draws[depths == texture["depth"]]
        for clut in np.unique(rows[:, 2]):
            result = sample(rows[rows[:, 2] == clut], slots, owner, texture)
            if result:
                samples.append(result)
    return sorted(samples, key=lambda row: (row["slot"], -row["draws"]))


def collect(args, cast, textures):
    archive = args.project / "work/t1-extracted/disc" / cast["archive"]
    with tempfile.TemporaryDirectory(dir=args.binary.parent) as tmp:
        trace, end = capture(args, cast, Path(tmp))
        samples = survey(trace, list(spells.entries(archive)), textures, end)
    print(f"{archive.name} · {len(samples)} confirmed views", flush=True)
    return archive.name, {
        "sha256": hashlib.sha256(archive.read_bytes()).hexdigest(),
        "cast": cast["id"],
        "through": end,
        "samples": samples,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("project", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--build", required=True, type=Path)
    parser.add_argument("--validation", type=Path, default=Path("build/validation"))
    parser.add_argument("--disc", type=Path)
    parser.add_argument("--jobs", type=int, choices=(1, 2), default=1)
    parser.add_argument("--ids", nargs="+", type=int)
    args = parser.parse_args()
    args.validation = args.validation.resolve()
    args.work = args.validation / "casts/evidence"
    args.disc = paths.require_disc(parser, args.disc, allow_tree=False)
    effects = json.loads((args.validation / "spells/index.json").read_text())["effects"]
    rows = json.loads((args.validation / "casts/index.json").read_text())["casts"]
    textures = {e["archive"]: e["textures"] for e in effects if e["textures"]}
    selected = [
        row
        for row in rows
        if row["archive"] in textures and (not args.ids or row["id"] in args.ids)
    ]
    if not selected or (args.ids and set(args.ids) != {row["id"] for row in selected}):
        raise ValueError("Expected direct cast IDs with archived textures")
    if args.output.exists():
        raise FileExistsError(args.output)
    args.output.parent.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory(dir=args.output.parent.resolve()) as tmp:
        args.binary = observer(args.build.resolve(), Path(tmp))
        with ThreadPoolExecutor(args.jobs) as pool:
            result = dict(
                pool.map(
                    lambda row: collect(args, row, textures[row["archive"]]), selected
                )
            )
    with args.output.open("x") as target:
        json.dump(result, target, indent=2)
        target.write("\n")


if __name__ == "__main__":
    main()
