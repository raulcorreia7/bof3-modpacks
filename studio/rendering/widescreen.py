"""Capture fixed 4:3 and 21:9 menu and boss pairs with identical input and clocks.

Run python -m studio widescreen --binary PATH --disc PATH after studio.rendering.fields.
The output contains only PNGs and a comparison index. Cards stay in scratch.
"""

import argparse
import json
import os
import shutil
import subprocess
import tempfile
from pathlib import Path

from PIL import Image, ImageChops

from capture_fields import MANIFEST
from pack_writer import write_pack

from .. import paths
from .casts import ENEMIES, enemy_fixture
from .routes import ensure_route

SCENES = {
    "menu": {2700: "Party menu", 3050: "Inventory"},
    "myria": {4050: "Myria"},
    "nue": {5514: "Mount Glaus · Nue"},
}

# Scene_RunMyriaBattle normally positions the multipart boss after the intro.
# In this fixture, move the intro actor out of sight, raise actor 5 and place
# the party before starting BATTLE_ENC_MYRIA. The game supplies the live AI.
MYRIA = b"""after(2400,function() game.field.warp(198,22,18,0) end)
after(2550,function() game.party.patch(0,{hp=900,max_hp=900,defense=900}) end)
after(2900,function() game.field.actors.patch(0,{x=20,y=18,z=-4096}) end)
after(2950,function() game.field.actors.patch(5,{x=17,y=18,z=0}) end)
after(3000,function() game.field.patch(0,{x=23,y=18,z=0}) end)
after(3050,function() game.battle.start(55) end)
"""


def myria_saves(seed, folder):
    shutil.copytree(seed, folder)
    path = folder / "card1.mcr"
    card = bytearray(path.read_bytes())
    # ScenarioState is the first member of SaveData in the first card slot.
    if len(card) != 0x20000 or card[0x2000:0x2002] != b"SC" or card[0x2200] != 1:
        raise ValueError("Expected a USA scenario-one camp seed")
    stored = int.from_bytes(card[0x2270:0x2272], "little")
    card[0x2270:0x2272] = bytes(2)
    if sum(card[0x2200:0x32B0]) & 65535 != stored:
        raise ValueError("Invalid camp seed checksum")
    card[0x2200] = 15
    card[0x2270:0x2272] = (sum(card[0x2200:0x32B0]) & 65535).to_bytes(2, "little")
    path.write_bytes(card)


def encounter(work, scene):
    mods = work / "mods"
    mods.mkdir(exist_ok=True)
    route = ensure_route("fields").read_text()
    if scene == "menu":
        route += (
            "wait vblanks 305\nhold square for 6\nwait vblanks 165\n"
            "hold cross for 6\nwait vblanks 600\n"
        )
    else:
        if scene == "myria":
            script = MYRIA
            route += "wait vblanks 1200\npress cross every 30 for 9000\n"
        else:
            code, route = enemy_fixture(ENEMIES[1])
            script = code.encode()
        manifest = MANIFEST.replace(b"fieldscan", b"cast").replace(
            b'"party.write"', b'"party.write","battle.write"'
        )
        write_pack(
            mods / "cast.pk4",
            {"mod.toml": manifest, "scripts/control.luau": script},
        )
    (work / "route.txt").write_text(route)


def capture(args, work, scene, aspect):
    out = work / aspect
    saves = out / "saves"
    if scene == "myria":
        myria_saves(args.seed, saves)
    else:
        shutil.copytree(args.seed, saves)
    ticks = SCENES[scene]
    command = [
        args.binary.resolve(),
        "--headless",
        "--fast-cd-load",
        "--internal-res",
        "2",
        "--set",
        "video.look_preset=vanilla",
        "--set",
        "video.aspect=display",
        "--set",
        f"video.widescreen={aspect}",
        "--mods-dir",
        work / "mods",
        "--input",
        work / "route.txt",
        "--frames",
        str(max(ticks) + 1),
        "--shot",
        ",".join(map(str, ticks)),
        "--out",
        out,
    ]
    if scene != "menu":
        command.extend(["--mod", "cast"])
    subprocess.run(
        [*command, args.disc.resolve()],
        cwd=work,
        timeout=120,
        check=True,
        env=dict(
            os.environ,
            XDG_CONFIG_HOME=str(out),
            XDG_CACHE_HOME=str(out),
            BOF3_SAVE_DIR=str(saves),
            SDL_VIDEO_DRIVER="offscreen",
            SDL_AUDIO_DRIVER="dummy",
        ),
    )
    report = json.loads((out / "report.json").read_text())
    loaded = {i["image"] for i in report["images"]}
    required = {
        "myria": "emi/boss/boss055/16",
        "nue": "emi/boss/boss002/16",
        "menu": "emi/world02/area090/13",
    }
    if report["reason"] != "frames reached" or required[scene] not in loaded:
        raise ValueError(f"{scene}: replay failed to reach the intended scene")
    return report["images"]


def pair(work, output, scene, tick):
    from .frames import compare

    filename = f"shot-{tick}.png"
    with (
        Image.open(work / "off" / filename) as a,
        Image.open(work / "21_9" / filename) as b,
    ):
        narrow, wide = a.convert("RGB"), b.convert("RGB")
    if narrow.size != (640, 480) or wide.size != (1120, 480):
        raise ValueError(f"{scene}: unexpected aspect or resolution")
    center = wide.crop((240, 0, 880, 480))
    if ImageChops.difference(narrow, center).getbbox() or not narrow.getbbox():
        raise ValueError(f"{scene}: center mismatch or blank capture at {tick}")
    padded = Image.new("RGB", wide.size)
    padded.paste(narrow, (240, 0))
    left = output / f"a-{tick}.png"
    right = output / f"b-{tick}.png"
    padded.save(left)
    wide.save(right)
    changed, peak, blank = compare(left, right)
    if blank or not changed:
        raise ValueError(f"{scene}: empty extension")
    return {"scene": scene, "tick": tick, "changed": changed, "peak": peak}


def check_menu(output):
    # The same wallpaper borders both menus. Sliding panels parked immediately
    # outside the retail viewport must not appear in the extra columns.
    with (
        Image.open(output / "b-2700.png") as party,
        Image.open(output / "b-3050.png") as items,
    ):
        diff = ImageChops.difference(party, items)
        if (
            diff.crop((0, 0, 240, 480)).getbbox()
            or diff.crop((880, 0, 1120, 480)).getbbox()
        ):
            raise ValueError("Menu controls leaked into widescreen wallpaper")


def rows(root, wiring):
    from .frames import stage_group

    source = wiring / "widescreen"
    index = source / "index.json"
    if not index.exists():
        return
    for row in json.loads(index.read_text())["records"]:
        scene, tick = row["scene"], row["tick"]
        title = SCENES[scene][tick]
        folder = root / "scenes" / f"wide-{scene}"
        folder.mkdir(parents=True, exist_ok=True)
        before, after = f"a-{tick}", f"b-{tick}"
        sources = {name: source / f"{name}.png" for name in (before, after)}
        result = stage_group(folder, tick, sources, before)
        if result[after] != (row["changed"], row["peak"], False):
            raise ValueError(f"Changed widescreen capture for {scene} at {tick}")
        urls = [
            (folder / f"{name}.png").relative_to(root).as_posix() for name in sources
        ]
        yield ["ultrawide", "", tick, title, *result[after], *urls]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default=paths.binary(), type=Path)
    parser.add_argument("--disc", type=Path)
    parser.add_argument("--validation", type=Path, default=Path("build/validation"))
    parser.add_argument("--seed", type=Path)
    args = parser.parse_args()
    args.disc = paths.require_disc(parser, args.disc)
    if not args.seed:
        args.seed = args.validation / "field4x/seed/saves"
        if not (args.seed / "card1.mcr").is_file():
            args.seed = args.validation / "field-matrix/seed/saves"
    dest = args.validation / "widescreen"
    records = []
    with tempfile.TemporaryDirectory(dir=args.validation) as tmp:
        output = Path(tmp).resolve()
        for scene, ticks in SCENES.items():
            work = output / scene
            work.mkdir()
            encounter(work, scene)
            if capture(args, work, scene, "off") != capture(args, work, scene, "21_9"):
                raise ValueError(f"{scene}: divergent image sequence")
            records.extend(pair(work, output, scene, tick) for tick in ticks)
        check_menu(output)
        (output / "index.json").write_text(
            json.dumps({"version": 1, "records": records})
        )
        dest.mkdir(exist_ok=True)
        for path in output.glob("*.png"):
            path.replace(dest / path.name)
        (output / "index.json").replace(dest / "index.json")


if __name__ == "__main__":
    main()
