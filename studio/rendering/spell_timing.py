"""Measure direct USA battle actions in a disposable Linux Enhanced observer."""

import argparse
import json
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import NamedTuple

import numpy as np

from .. import paths
from . import spell_survey, spells


class Frame(NamedTuple):
    tick: int
    mode: int
    step: int
    sub: int
    ui: int
    flags: int
    cursor: int
    actor: int
    command: int
    action: int
    pending: int
    effects: list[tuple[int, int, int]]

    @property
    def playing(self):
        # BATTLE_MODE_TURNS, Battle_RunTurnEffect, Battle_TurnEffectPlay.
        return (self.mode, self.step, self.sub) == (3, 2, 0)


def parse_trace(path):
    frames = []
    for line in path.read_text().splitlines():
        fields = line.split()
        slots = [tuple(map(int, item.split(":"))) for item in fields[11:]]
        frame = Frame(*map(int, fields[:11]), slots)
        if frames and frames[-1].tick >= frame.tick:
            raise ValueError("Non-monotonic action trace")
        frames.append(frame)
    if not frames:
        raise ValueError("No battle records observed. Check the game.so symbols.")
    return frames


def timing(cast, frames, events):
    """Return VBlank offsets from the verified load, including the first subsequent turn."""
    loaded = cast["loaded"]
    action = cast.get("resolvedId", cast["id"])
    selection = cast.get("resolvedSelection", cast["selection"])
    first = next(
        (i for i, f in enumerate(frames) if f.tick >= loaded and f.playing), None
    )
    if first is None:
        raise ValueError(f"No effect phase for {cast['id']}")
    active = frames[first]
    caster = int(cast["proof"].split()[0].removeprefix("caster="))
    if (active.actor, active.command, active.action) != (caster, 4, action):
        raise ValueError(f"Different command active for {cast['id']}")
    end = next(
        (i for i in range(first, len(frames)) if not frames[i].playing), len(frames)
    )
    effect = frames[first:end]
    if any(
        (f.cursor, f.actor, f.command, f.action) != (active.cursor, caster, 4, action)
        for f in effect
    ):
        raise ValueError(f"Action changed within the effect phase for {cast['id']}")

    def elapsed(frame):
        return frame.tick - loaded if frame else None

    def last_slot(mode, kind=None):
        for frame in reversed(effect):
            if any(
                m == mode and (kind is None or t == kind) for _, m, t in frame.effects
            ):
                return elapsed(frame)
        return None

    # Mode 2 identifies the selection callback. Its separate mode 1 magic
    # actors and damage reactions can continue after that callback exits.
    callback = last_slot(2, selection)
    if callback is None:
        raise ValueError(f"No matching action slot for {cast['id']}")
    after = frames[end:]
    leave = next((f for f in after if f.mode != 3 or f.step == 0), None)
    turn = next((f for f in after if (f.mode, f.step, f.sub) == (3, 0, 1)), None)
    play = next((f for f in after if (f.mode, f.step) == (3, 1)), None)
    next_magic = next(
        (
            e["vblank"] - loaded
            for e in events
            if e["vblank"] > loaded and e["image"].startswith("emi/bmagic/")
        ),
        None,
    )
    return {
        "id": cast["id"],
        "name": cast["name"],
        "loaded": loaded,
        "archive": cast["archive"],
        "selection": selection,
        "effectStart": elapsed(active),
        "callback": callback,
        "magic": last_slot(1),
        "lastEffect": elapsed(effect[-1]),
        "finished": elapsed(after[0]) if after else None,
        "leaveTurn": elapsed(leave),
        "afterTurnMode": leave.mode if leave else None,
        "leaveRound": elapsed(next((f for f in after if f.mode != 3), None)),
        "nextAction": elapsed(turn),
        "nextActionType": turn.command if turn else None,
        "nextActionCaster": turn.actor if turn else None,
        "nextActionPlay": elapsed(play),
        "nextMagic": next_magic,
        "observedThrough": elapsed(frames[-1]),
        "proof": cast["proof"],
    }


def last_draw(trace, archive, textures, result):
    """Exclude later attacks reusing the spell pages, even with no later BMAGIC load."""
    if not textures or not trace.stat().st_size:
        return None
    through = result["loaded"] + (result["finished"] or result["observedThrough"] + 1)
    # The observer writes its initial 128x256-word page only on the first
    # textured submission. It can belong entirely to a later action.
    first = np.fromfile(trace, "<u2", count=1, offset=128 * 256 * 2)
    if len(first) and first[0] >= through:
        return None
    views = spell_survey.survey(trace, list(spells.entries(archive)), textures, through)
    return max((v["ticks"][1] - result["loaded"] for v in views), default=None)


def collect(args, cast):
    with tempfile.TemporaryDirectory(dir=args.binary.parent) as tmp:
        folder = Path(tmp)
        trace, _ = spell_survey.capture(args, cast, folder, duration=args.duration)
        report = json.loads((folder / "report.json").read_text())
        result = timing(cast, parse_trace(folder / "actions.txt"), report["images"])
        archive = args.project / "work/t1-extracted/disc" / cast["archive"]
        result["draw"] = last_draw(
            trace, archive, args.textures[cast["archive"]], result
        )
        print(
            f"{cast['id']:03} finished {result['finished']}  next turn {result['nextAction']}",
            flush=True,
        )
        return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("project", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--build", type=Path, required=True)
    parser.add_argument(
        "--validation", type=Path, default=Path("build/validation/direct-casts")
    )
    parser.add_argument(
        "--catalog", type=Path, default=Path("build/validation/spells/index.json")
    )
    parser.add_argument("--disc", type=Path)
    parser.add_argument("--duration", type=int, default=1400)
    parser.add_argument("--jobs", type=int, choices=(1, 2, 3), default=2)
    parser.add_argument("--ids", type=int, nargs="+")
    args = parser.parse_args()
    args.disc = paths.require_disc(parser, args.disc, allow_tree=False)
    args.validation = args.validation.resolve()
    args.work = args.validation / "casts/evidence"
    args.textures = {
        e["archive"]: e["textures"]
        for e in json.loads(args.catalog.read_text())["effects"]
    }
    rows = json.loads((args.validation / "casts/index.json").read_text())["casts"]
    selected = sorted(
        (r for r in rows if not args.ids or r["id"] in args.ids), key=lambda r: r["id"]
    )
    if not selected or (args.ids and set(args.ids) != {r["id"] for r in selected}):
        parser.error("Choose verified IDs from the direct cast index")
    if any(not r.get("proof") or r["ids"] != [r["id"]] for r in selected):
        parser.error("Expected a direct cast index")
    if any(not r["tick"] < r["loaded"] + args.duration < 65536 for r in selected):
        parser.error(
            "Duration must cover every requested poster within the 16-bit GPU clock"
        )
    if args.output.exists():
        raise FileExistsError(args.output)
    args.output.parent.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory(dir=args.output.parent.resolve()) as tmp:
        args.binary = spell_survey.observer(
            args.build.resolve(), Path(tmp), timing=True
        )
        with ThreadPoolExecutor(args.jobs) as pool:
            result = list(pool.map(lambda row: collect(args, row), selected))
    with args.output.open("x") as output:
        json.dump(result, output, indent=2)
        output.write("\n")


if __name__ == "__main__":
    main()
