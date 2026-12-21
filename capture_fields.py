"""Reproduce the verified USA field captures using disposable camp cards."""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

from pack_writer import write_pack
from studio.rendering.routes import checked_report

MANIFEST = b"""api_version = 1
api = 1
id = "fieldscan"
name = "Field Scan"
capabilities = ["party.write"]
"""
CONTROL = """local areas = %s
local i = 1
local nextTime = 2200
every(60, function()
    local t = game.time.frame()
    if t < nextTime or i > #areas then return end
    local f = game.field.get()
    if f.mode == 2 and f.request == 0 then
        game.field.warp(areas[i][1], areas[i][2], areas[i][3], 0)
        i += 1
        nextTime = t + 420
    end
end)
"""


def capture(args, name, spec, source):
    folder = args.work / name
    folder.mkdir()
    saves = folder / "saves"
    shutil.copytree(args.camp, saves)
    steps = spec["steps"]
    values = ",".join(f"{{{int(a)},{int(x)},{int(y)}}}" for a, x, y in steps)
    write_pack(
        folder / "fieldscan.pk4",
        {
            "mod.toml": MANIFEST,
            "scripts/control.luau": (CONTROL % ("{" + values + "}")).encode(),
        },
    )
    captures = folder / "textures"
    log = folder / "log"
    subprocess.run(
        [
            args.binary,
            "--headless",
            "--internal-res",
            "2",
            "--fast-cd-load",
            "--set",
            "video.texture_scale=4x",
            "--set",
            "video.texture_policy=all",
            "--mods-dir",
            folder,
            "--mod",
            "fieldscan",
            "--out",
            log,
            "--dump-textures",
            captures,
            "--input",
            source,
            "--frames",
            str(2600 + 420 * len(steps)),
            args.disc,
        ],
        env=dict(
            os.environ,
            BOF3_SAVE_DIR=str(saves.resolve()),
            SDL_VIDEO_DRIVER="offscreen",
            SDL_AUDIO_DRIVER="dummy",
        ),
        timeout=120,
        check=True,
    )
    report = checked_report(log)
    loaded = {
        int(match[1])
        for row in report["images"]
        if row["vblank"] > 2200
        and (match := re.search(r"world\d+/area(\d+)", row["image"]))
    }
    if sorted(loaded) != spec["loaded"] or report["reason"] != "frames reached":
        raise RuntimeError(f"Unexpected area sequence for {name}")
    return f"{spec['group']}={captures}"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in (
        "enhanced",
        "binary",
        "disc",
        "camp",
        "comfy",
        "models",
        "packs",
        "work",
    ):
        parser.add_argument(key, type=Path)
    args = parser.parse_args()
    sys.path.insert(0, str(args.enhanced.resolve() / "tools"))
    import route

    args.work.mkdir(parents=True)
    source = args.work / "input.txt"
    script = route.load(route.ROUTES_DIR / "h3-start.txt").flat
    prefix, separator, _ = script.partition("hold down left")
    if not separator:
        raise ValueError("Camp route has changed")
    source.write_text(prefix)
    routes = json.loads(Path(__file__).with_name("field_routes.json").read_text())
    groups = [capture(args, name, spec, source) for name, spec in routes.items()]
    subprocess.run(
        [
            sys.executable,
            Path(__file__).with_name("faithful.py"),
            args.comfy,
            args.models,
            args.work / "output",
            "--extend",
            args.packs,
            *groups,
        ],
        check=True,
    )


if __name__ == "__main__":
    main()
