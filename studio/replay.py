"""Run a repeatable, isolated USA disc comparison through the actual launcher."""

import argparse
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from . import paths
from .build import PROFILES
from .rendering.routes import ensure_route, route_error
from .styles import EDITIONS, edition_root
from .verify import verify_pack

SHOTS = "1000,1500,1850,3500,8000,16000,24000,32000,44600,47000,56100,56700,57250,58700,61000,61320,61530"


def command(edition, profile, options, *, binary=None, disc=None, root=None):
    if profile != "control":
        cmd = [sys.executable, "-m", "studio", "launch", "--edition", edition]
        for flag, value in (("--binary", binary), ("--disc", disc), ("--root", root)):
            if value is not None:
                cmd.extend([flag, value])
        if profile:
            cmd.extend(["--profile", profile])
        return [*cmd, "--", *options]

    # The play launcher deliberately requires textures. A control enables only the display preset.
    packs = edition_root(root or paths.studio_root(), edition) / "packs"
    name = f"{edition}-4x"
    records = json.loads((packs / "catalog.json").read_text())["packs"]
    (record,) = (r for r in records if r["file"] == f"{name}.pk4" and not r["textures"])
    verify_pack(packs / record["file"], record)
    return [
        binary or paths.binary(),
        "--mods-dir",
        packs,
        "--mod",
        name,
        "--internal-res",
        "4",
        *options,
        paths.disc(disc),
    ]


def validate(output, control):
    log = (output / "log.txt").read_text()
    report = json.loads((output / "report.json").read_text())
    if failure := route_error(log, report):
        raise RuntimeError(f"Invalid replay in {output}: {failure}")
    if not any("area029/" in row["image"] for row in report["images"]):
        raise RuntimeError(
            f"Replay missed the expected route. Inspect {output}/log.txt"
        )
    if control and "Using replacement texture" in log:
        raise RuntimeError("The control replay loaded replacement textures")
    if {p.name for p in output.glob("shot-*.png")} != {
        f"shot-{tick}.png" for tick in SHOTS.split(",")
    }:
        raise RuntimeError("Unexpected replay frames")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("edition", choices=EDITIONS)
    parser.add_argument(
        "--profile",
        choices=(*PROFILES, "control"),
        help="Use control for a 4x display profile with texture packs disabled",
    )
    parser.add_argument("--binary", type=Path)
    parser.add_argument("--disc", type=Path)
    parser.add_argument("--root", type=Path)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--input", type=Path)
    args = parser.parse_args()
    args.disc = paths.require_disc(parser, args.disc)
    args.input = args.input or ensure_route("yraall-party-shop-battle")
    if args.out.exists() and any(args.out.iterdir()):
        parser.error("Choose a fresh output directory to avoid mixing captures")
    options = [
        "--headless",
        "--fast-cd-load",
        "--out",
        args.out,
        "--input",
        args.input,
        "--frames",
        "62000",
        "--shot",
        SHOTS,
    ]
    with tempfile.TemporaryDirectory() as saves:
        subprocess.run(
            command(
                args.edition,
                args.profile,
                options,
                binary=args.binary,
                disc=args.disc,
                root=args.root,
            ),
            env=dict(
                os.environ,
                BOF3_SAVE_DIR=saves,
                XDG_CACHE_HOME=saves,
                SDL_VIDEO_DRIVER="offscreen",
                SDL_AUDIO_DRIVER="dummy",
            ),
            check=True,
        )
    validate(args.out, args.profile == "control")


if __name__ == "__main__":
    main()
