"""Replay Enhanced's USA routes on private memory cards and build 4x packs."""

import argparse
import os
import shutil
import subprocess
import sys
from pathlib import Path

from studio.rendering.routes import checked_report

JOURNEY = "yraall-party-shop-battle"
# Each cumulative dump ends just before the next scene introduces its textures.
ROUTES = [
    ("title", "boot-to-title", 2000),
    ("menus", "load-empty-slot", 4000),
    ("menus", JOURNEY, 2200),
    ("dauna", JOURNEY, 22600),
    ("woods", JOURNEY, 44120),
    ("map", JOURNEY, 45284),
    ("mcneil", JOURNEY, 54000),
    ("party", JOURNEY, 57500),
    ("mcneil", JOURNEY, 58566),
    ("shop", JOURNEY, 59500),
    ("battle", JOURNEY, 62000),
    ("camp", "save-and-load", 93000),
    ("dauna", "dauna-start-menu", 9000),
]
CAMP_ROUTES = [
    "ambush",
    "bunyan-approach",
    "bunyan-plate",
    "cedar-woods",
    "inn",
    "levelup",
    "rei-leads",
    "story",
]
ROUTES.extend(("journey", f"h3-{name}", 30000) for name in CAMP_ROUTES)
ROUTES.extend(
    ("glaus", f"h3-{name}", 30000) for name in ("camp-save", "gameover", "mtglaus")
)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("enhanced", "binary", "disc", "comfy", "models", "work"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    sys.path.insert(0, str(args.enhanced.resolve() / "tools"))
    import route

    work = args.work.resolve()
    work.mkdir(parents=True)
    groups = []
    for group, name, frames in ROUTES:
        folder = work / f"{name}-{frames}"
        folder.mkdir()
        saves = folder / "saves"
        if name.startswith("h3-"):
            shutil.copytree(work / "save-and-load-93000/saves", saves)
        script = route.load(route.ROUTES_DIR / f"{name}.txt")
        flags = set(script.requires)
        if name.startswith("h3-"):
            flags.add("fast-cd-load")
        source = folder / "input.txt"
        source.write_text(script.flat)
        captures = folder / "captures"
        subprocess.run(
            [
                args.binary,
                "--headless",
                "--internal-res",
                "2",
                "--set",
                "video.texture_scale=4x",
                "--set",
                "video.texture_policy=all",
                "--out",
                folder / "log",
                "--dump-textures",
                captures,
                "--frames",
                str(frames),
                "--input",
                source,
                *(f"--{flag}" for flag in sorted(flags)),
                args.disc,
            ],
            check=True,
            env=dict(
                os.environ,
                SDL_VIDEO_DRIVER="offscreen",
                SDL_AUDIO_DRIVER="dummy",
                BOF3_SAVE_DIR=str(saves),
            ),
        )
        checked_report(folder / "log")
        if not any(captures.glob("*.bin")):
            raise RuntimeError(
                f"No textures from {name}. Check Vulkan and the route log."
            )
        groups.append(f"{group}={captures}")
    subprocess.run(
        [
            sys.executable,
            Path(__file__).with_name("faithful.py"),
            args.comfy,
            args.models,
            work / "output",
            *groups,
        ],
        check=True,
    )


if __name__ == "__main__":
    main()
