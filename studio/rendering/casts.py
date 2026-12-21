"""Capture ability stills from reproducible USA battle replays.

From mods, run python -m studio casts --binary PATH after the spell catalog
and routes are built. Field replays need field4x/seed/saves from studio.rendering.fields.
Use --direct to verify each assigned action separately in direct-casts/casts.
Only index.json and its referenced images are public.
The private evidence folder contains the candidate frames, logs and fixtures.
"""

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import tempfile
import tomllib
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
from functools import cache
from pathlib import Path

import numpy as np
from PIL import Image

from capture_fields import MANIFEST
from pack_writer import write_pack

from .. import paths
from .comparison import settings
from .fields import digest
from .routes import ensure_route, route_error

# Whelp is character index 7. The public skills domain has ten rows per character.
ASSIGN = """after(6200,function()
    game.party.skills.patch(70,{attack=%d})
    game.party.patch(7,{ap=199,max_ap=199})
end)
"""
COMMAND = """
wait image emi/boss/boss001/13 timeout 900
wait vblanks 130
hold up for 8
hold up cross for 6
wait vblanks 67
hold cross for 6
wait vblanks 60
hold cross for 6
wait vblanks 600
"""
# Yraall's ordinary battle allows a living caster, knocked-out ally or
# character-specific pose that the opening boss sequence cannot supply.
FIELD = {
    20: 3620,
    44: 3720,
    50: 3670,
    64: 3880,
    76: 3770,
    77: 3770,
    129: 3640,
    138: 3670,
    145: 3720,
    150: 3790,
    151: 3860,
    161: 3630,
    180: 3770,
    181: 3770,
}
APPROACH = """
wait image emi/world00/area029/13 timeout 900
wait vblanks 180
hold up right for 200
hold down left for 120
wait vblanks 180
"""
PARTY = """after(2400,function()
    game.party.set_lineup({%s})
    game.field.warp(29,27,27,0)
end)
after(2550,function()
    game.party.skills.patch(%d,{attack=%d,healing=%d,assist=%d,skill=%d})
    %s
    game.party.patch(%d,{ap=199,max_ap=199,agility=200})
end)
"""


def field_fixture(ability, *, direct=False):
    caster = 4 if ability == 64 else 0
    revive = ability in (76, 77, 180, 181)
    party = "0,3" if revive else str(caster)
    target = "game.party.patch(3,{hp=0,status=16384})" if revive else ""
    if ability == 151:
        target = "game.genes.unlock(0,true)"
    assignment = PARTY % (
        party,
        10 * caster,
        ability,
        ability,
        ability,
        ability,
        target,
        caster,
    )
    route = ensure_route("fields").read_text() + APPROACH
    if direct and ability == 64:
        # Rei starts on the map in the generated save. Let the title menu
        # and field settle around the last confirmation on the card screen.
        assignment = assignment[assignment.index("after(2550,") :]
        route = route.replace(
            "wait image emi/world02/area090/13 timeout 900",
            "wait image emi/world00/area029/13 timeout 900",
        ).replace("wait vblanks 90\n", "wait vblanks 375\n")

    route += COMMAND[COMMAND.index("wait vblanks 130") :].replace(
        "wait vblanks 130", "wait vblanks 180"
    )
    if ability == 151:
        route = route.replace(
            "wait vblanks 600",
            "wait vblanks 80\nhold cross for 6\nwait vblanks 55\nhold up for 6\nhold up cross for 6\nwait vblanks 1200",
        )
    if revive:
        route = route.replace(
            "wait vblanks 60\n", "wait vblanks 42\nhold left for 6\nwait vblanks 25\n"
        )
    return assignment, route


TICKS = (7250, *range(7290, 7483, 16))
# Reviewed contact sheets for small impacts, dark effects and command text
# where brightness alone would favor a return to the idle pose.
PICKS = {
    3: 7306,
    4: 7322,
    5: 7338,
    13: 7290,
    26: 7290,
    43: 7370,
    45: 7338,
    54: 7386,
    55: 7370,
    60: 7482,
    65: 7322,
    66: 7290,
    68: 7482,
    93: 7426,
    96: 7348,
    102: 7386,
    109: 7418,
    110: 7402,
    113: 7482,
    114: 7532,
    111: 7290,
    117: 7290,
    125: 7290,
    126: 7530,
    131: 7570,
    132: 7402,
    135: 7322,
    146: 7354,
    149: 7338,
    156: 7338,
    159: 7354,
    213: 7354,
    216: 7338,
    223: 7386,
}


# Direct-only picks retain the reviewed frames in existing grouped catalogs.
DIRECT_PICKS = {
    2: 7306,
    10: 7250,
    12: 7290,
    23: 7250,
    24: 7250,
    25: 7250,
    28: 7306,
    30: 7418,
    31: 7418,
    34: 7354,
    35: 7354,
    36: 7306,
    37: 7322,
    39: 7322,
    40: 7370,
    42: 7290,
    64: 4400,
    75: 7450,
    83: 7418,
    84: 7450,
    85: 7450,
    89: 7418,
    90: 7418,
    107: 7386,
    113: 7626,
    129: 3670,
    140: 7322,
    142: 7306,
    148: 7290,
    153: 7370,
    164: 7250,
    169: 7322,
    170: 7306,
    179: 7450,
    184: 7450,
    185: 7418,
    186: 7450,
    187: 7450,
    188: 7402,
    189: 7434,
    190: 7418,
    191: 7418,
    192: 7418,
    195: 7418,
    198: 7338,
    204: 7386,
    209: 7386,
    211: 7418,
    212: 7402,
    222: 7338,
    225: 7370,
}


# These actions need actual enemies. Preserve their original AI and moves.
# Use the area actor setup in AREA023 and AREA067 and the battle origins
# from scena01/rooftop_confrontation and scena06/maekyss_gorge.
@dataclass(frozen=True)
class EnemyCast:
    caster: str
    scene: str
    area: str
    area_tick: int
    boss: str | None
    load_tick: int
    tick: int
    end: int
    command: str
    proof: str


ENEMIES = {
    1: EnemyCast(
        "Nue",
        "Mount Glaus",
        "world00/area023/13",
        2514,
        "boss002",
        5310,
        5514,
        6170,
        """after(2300,function() game.flags.story.set(73,true) end)
after(2350,function() game.flags.story.set(74,false) end)
after(2400,function() game.field.warp(23,30,26,0) end)
after(3000,function() game.field.patch(0,{x=30,y=26}) end)
after(3050,function() game.battle.start(2) end)
""",
        "caster=3 target=2 ability=1",
    ),
    18: EnemyCast(
        "Gonghead",
        "Mount Glaus",
        "world00/area023/13",
        2514,
        None,
        3810,
        3914,
        4420,
        """after(2300,function() game.flags.story.set(73,true) end)
after(2350,function() game.flags.story.set(74,true) end)
after(2400,function() game.field.warp(23,31,56,0) end)
after(2600,function()
    for i=0,7 do data.patch("formations",i,{weight=if i==1 then 16 else 0}) end
    game.field.patch(0,{steps=200})
end)
""",
        "caster=4 target=0 ability=18",
    ),
    116: EnemyCast(
        "Stallion",
        "Maekyss Gorge",
        "world01/area067/14",
        2512,
        "boss024",
        4680,
        4780,
        5300,
        """after(2400,function() game.field.warp(67,29,29,0) end)
after(2990,function() game.field.actors.patch(24,{x=30,y=30}) end)
after(3000,function() game.field.patch(0,{x=29,y=29}) end)
after(3050,function() game.battle.start(24) end)
""",
        "caster=3 target=0 ability=116",
    ),
}
ABILITY_TRACE = """mods.on("battle.ability_use",function(c,t,a)
    mods.log("caster="..c.." target="..t.." ability="..a)
end)
"""
# HOOK_ABILITY_USE fires while applying a hit. Misses, scripted actions and
# long windups can reach the selected effect without producing a hit event.
# USA GAME_MODE_BATTLE = 5, BATTLE_ACTION_ABILITY = 4.
ACTION_TRACE = """local seen = false
every(4,function()
    if seen or game.time.frame() < %d then return end
    local b = game.battle.state()
    if b.mode == 5 and b.acting == 0 and b.action_type == 4 and b.action_id > 0 then
        mods.log("caster=0 selector="..b.target.." ability="..b.action_id)
        seen = true
    end
end)
"""
# Distinct IDs in the USA BATTLE.EMI slot 3 random pools at 801EAC58/801EAC78.
# Battle_PickTarget rewrites the selected command before loading the effect.
RECALL = {70, 75, 82, 84, 85, 91, 92, 94, 95, 97, 98, 100, 101, 103, 118}
SHUFFLE = RECALL | {55, 71, 93, 96, 102, 106, 107, 108}
RANDOM_ACTIONS = {36: RECALL, 37: SHUFFLE, 140: SHUFFLE}
ROLL_TRACE = """local requested = nil
local seen = false
every(1,function()
    if seen or game.time.frame() < 7000 then return end
    local b = game.battle.state()
    if b.mode == 5 and b.acting == 0 and b.action_type == 4 and b.action_id > 0 then
        if requested == nil then
            requested = b.action_id
        elseif b.action_id ~= requested then
            mods.log("caster=0 selector="..b.target.." ability="..requested.." resolved="..b.action_id)
            seen = true
        end
    end
end)
"""
TRACE = (
    ABILITY_TRACE
    + """after(2550,function() game.party.patch(0,{hp=900,max_hp=900,defense=900}) end)
"""
)


def _camp_card(seed: bytes, *, weretiger: bool) -> bytes:
    """Derive a disposable encounter from the generated USA slot-one fixture."""
    # decomp/include/menu/save.h and menu_load_game.c. SaveData starts
    # after the 0x200-byte icon in the first 0x2000-byte card block.
    if len(seed) != 0x20000 or seed[0x2000:0x2002] != b"SC" or seed[0x2200] != 1:
        raise ValueError("Expected the USA scenario 1 camp fixture")
    card = bytearray(seed)
    stored = int.from_bytes(card[0x2270:0x2272], "little")
    card[0x2270:0x2272] = bytes(2)
    if sum(card[0x2200:0x32B0]) & 0xFFFF != stored:
        raise ValueError("Invalid camp fixture checksum")
    if weretiger:
        # SaveData in menu/save_data.h. The early PLP034 party puts Rei
        # in section 2. Weretiger uses RTD00 or RTD01, so use PLP457
        # (g_PartyArchiveMembers[13], section 0) for Rei alone in Yraall.
        card[0x2224:0x2226] = (29).to_bytes(2, "little")
        card[0x2227] = 0
        card[0x2228:0x2230] = (27 << 16).to_bytes(4, "little") * 2
        card[0x2882:0x2888] = bytes((4, 255, 255)) * 2
        card[0x294C] = 0x80 | 13
    else:
        card[0x2200] = 6
    card[0x2270:0x2272] = (sum(card[0x2200:0x32B0]) & 0xFFFF).to_bytes(2, "little")
    return bytes(card)


def stallion_card(seed: bytes) -> bytes:
    """Return a scenario 6 variant of the generated USA slot-one fixture."""
    return _camp_card(seed, weretiger=False)


def enemy_fixture(enemy):
    route = ensure_route("fields").read_text()
    route += f"wait image emi/{enemy.area} timeout 900\nwait vblanks 180\n"
    route += (
        "wait vblanks 54\n"
        if enemy.boss
        else "hold up right for 60\nwait vblanks 210\n"
    )
    return enemy.command + TRACE, route + "press cross every 30 for 9000\n"


def sample_ticks(ability, *, direct=False):
    if direct and ability == 64:
        return (DIRECT_PICKS[64],)
    if direct and ability in DIRECT_PICKS:
        return tuple(sorted({*sample_ticks(ability), DIRECT_PICKS[ability]}))
    if ability in ENEMIES:
        return (ENEMIES[ability].tick,)
    if ability in FIELD:
        return (FIELD[ability],)
    return (
        tuple(sorted(set(TICKS).union([PICKS[ability]]))) if ability in PICKS else TICKS
    )


def selections(effects, *, direct=False):
    """Group by archive and callback unless each ID needs its own replay."""
    for effect in effects:
        groups = {}
        for ability in effect["abilities"]:
            groups.setdefault(ability["selection"], []).append(ability)
        for group in groups.values():
            ids = sorted(row["id"] for row in group)
            if not all(0 < i < 228 for i in ids):
                raise ValueError(f"Unexpected ability ids {ids}")
            # Prefer player-facing actions such as Heal over item aliases
            # within the same verified callback group.
            preferred = {8, 42, 70, 71, 77, 82, 88, 108}
            group.sort(key=lambda row: row["id"] not in preferred)
            if direct:
                for ability in group:
                    yield {
                        "archive": effect["archive"],
                        "ids": [ability["id"]],
                        "abilities": [ability],
                        "sharedIds": ids,
                    }
            else:
                yield {"archive": effect["archive"], "ids": ids, "abilities": group}


@cache
def aliases():
    # Several distinct EMI packages contain the same compiled overlay. The
    # image trace names that overlay by its first occurrence on the disc.
    overlays = paths.decomp_root() / "config/emi/bmagic"
    return {
        source.split("#")[0]: "emi/bmagic/"
        + target.parent.relative_to(overlays).as_posix()
        for target in overlays.glob("*/*/target.toml")
        for source in tomllib.loads(target.read_text()).get("copies", [])
    }


def archive_tick(report, archive, field=False, enemy=None):
    if report["reason"] != "frames reached":
        return None
    scene = (
        {"image": "emi/world00/area029/13", "vblank": 2510}
        if field
        else {"image": "emi/boss/boss001/13", "vblank": 6879}
    )
    if enemy:
        scene = {"image": "emi/" + enemy.area, "vblank": enemy.area_tick}
        if report.get("proof") != enemy.proof:
            return None
        if (
            enemy.boss
            and {"image": f"emi/boss/{enemy.boss}/16", "vblank": 3128}
            not in report["images"]
        ):
            return None
    if (
        field
        and archive == "BIN/BMAGIC/MAGIC064.EMI"
        and {
            "image": "emi/plchar/plp457/00",
            "vblank": 2346,
        }
        in report["images"]
    ):
        scene = {"image": "emi/world00/area029/13", "vblank": 2466}
    if scene not in report["images"]:
        return None
    target = archive.removeprefix("BIN/").removesuffix(".EMI").lower()
    for row in report["images"]:
        if row["image"].startswith("emi/bmagic/"):
            if enemy and row["vblank"] != enemy.load_tick:
                continue
            if row["image"].rsplit("/", 1)[0] == "emi/" + target or row[
                "image"
            ] == aliases().get(archive):
                return row["vblank"]
            return None
    return None


def evidence(args, ability):
    prefix = "enemy-" if ability in ENEMIES else "field-" if ability in FIELD else ""
    return args.work / f"{prefix}{ability:03}"


def setup_battle(args, ability, folder):
    """Create isolated battle inputs shared by still and motion captures."""
    enemy = ENEMIES.get(ability)
    mods = folder / "mods"
    mods.mkdir()
    route = args.work / "route.txt"
    manifest = MANIFEST.replace(b"fieldscan", b"cast")
    direct = getattr(args, "direct", False) or (args.work / "direct").is_file()
    end = max(sample_ticks(ability, direct=direct)) + 4
    if enemy or ability in FIELD:
        if enemy:
            end = enemy.end
            assignment, steps = enemy_fixture(enemy)
            manifest = manifest.replace(
                b'"party.write"', b'"party.write","battle.write","data.write"'
            )
        else:
            end = max(end, 4020)
            assignment, steps = field_fixture(ability, direct=direct)
        route = folder / "field.txt"
        route.write_text(steps)
        seed = (
            args.work / "field-seed"
            if direct
            else args.validation / "field4x/seed/saves"
        )
        shutil.copytree(seed, folder / "saves")
        if ability == 116 or (direct and ability == 64):
            card = folder / "saves/card1.mcr"
            card.write_bytes(_camp_card(card.read_bytes(), weretiger=ability == 64))
    else:
        assignment = ASSIGN % ability
        # These result panels wait for a button after the standard route.
        # One tap after its 600-VBlank hold preserves every reviewed still.
        if direct and ability in (58, 60, 65, 68, 216):
            route = folder / "dismiss.txt"
            route.write_text(
                (args.work / "route.txt").read_text() + "\nhold cross for 4\n"
            )
        (folder / "saves").mkdir()
    if ability:
        if direct and ability in RANDOM_ACTIONS:
            if ability == 140:
                # Trump is only selectable with an empty AP gauge.
                assignment += "after(6210,function() game.party.patch(7,{ap=0}) end)\n"
            assignment += ABILITY_TRACE + ROLL_TRACE
        elif not enemy and direct:
            assignment += ABILITY_TRACE + ACTION_TRACE % (
                3200 if ability in FIELD else 7000
            )
        write_pack(
            mods / "cast.pk4",
            {
                "mod.toml": manifest,
                "scripts/control.luau": assignment.encode(),
            },
        )
    return route, mods, end


def action_proof(log: str, ability: int) -> str | None:
    """Match the first player cast, never a later event or a numeric prefix."""
    for line in log.splitlines():
        event = re.search(
            r"(?:^|\s)pack=cast (caster=0 (?:target|selector)=-?\d+ ability=(\d+)(?: resolved=(\d+))?)$",
            line,
        )
        if not event:
            continue
        if int(event[2]) != ability:
            return None
        if ability in RANDOM_ACTIONS:
            if not event[3] or int(event[3]) not in RANDOM_ACTIONS[ability]:
                return None
        elif event[3]:
            return None
        return event[1]
    return None


def verified_event(directory, ability, result, *, direct=True):
    """Require a successful route and the matching event for direct actions."""
    log = directory / "log.txt"
    if not log.is_file():
        return False
    text = log.read_text()
    if route_error(text, result):
        return False
    if not direct or not ability:
        return True
    proof = result.get("proof")
    if not proof:
        return False
    if enemy := ENEMIES.get(ability):
        return proof == enemy.proof and any(
            line.endswith("pack=cast " + proof) for line in text.splitlines()
        )
    if proof != action_proof(text, ability):
        return False
    if ability in RANDOM_ACTIONS:
        return proof.endswith(f" resolved={result.get('resolvedId')}")
    return "resolvedId" not in result


def replay(args, ability):
    directory = evidence(args, ability)
    directory.mkdir(exist_ok=True)
    ticks = sample_ticks(ability, direct=args.direct)
    metadata = directory / "result.json"
    if metadata.exists():
        cached = json.loads(metadata.read_text())
        if all((directory / f"{t}.png").is_file() for t in ticks) and verified_event(
            directory, ability, cached, direct=args.direct
        ):
            return cached
        if args.index_only or (args.ids and ability and ability not in args.ids):
            return {"reason": "missing candidate frame or action evidence"}
    enemy = ENEMIES.get(ability)
    with tempfile.TemporaryDirectory(dir=directory) as tmp:
        folder = Path(tmp)
        route, mods, end = setup_battle(args, ability, folder)
        command = [
            args.binary,
            "--headless",
            "--fast-cd-load",
            *settings("original"),
            "--mods-dir",
            mods,
            "--input",
            route,
            "--frames",
            str(end),
            "--shot",
            ",".join(map(str, ticks)),
            "--out",
            folder,
        ]
        if ability:
            command.extend(["--mod", "cast"])
        env = dict(
            os.environ,
            XDG_CONFIG_HOME=str(folder),
            BOF3_SAVE_DIR=str(folder / "saves"),
            SDL_VIDEO_DRIVER="offscreen",
            SDL_AUDIO_DRIVER="dummy",
        )
        proc = subprocess.run(
            [*command, args.disc], env=env, timeout=60, capture_output=True, check=False
        )
        shutil.copyfile(folder / "log.txt", directory / "log.txt")
        if proc.returncode:
            for trace in folder.glob("crash-*/backtrace.txt"):
                shutil.copyfile(trace, directory / "backtrace.txt")
            return {"reason": "replay failed"}
        report = json.loads((folder / "report.json").read_text())
        text = (folder / "log.txt").read_text()
        if failure := route_error(text, report):
            return {"reason": failure}
        if [shot["vblank"] for shot in report["artifacts"]["shots"]] != list(ticks):
            return {"reason": "incomplete replay"}
        result = {key: report[key] for key in ("reason", "images")}
        if args.direct and (
            report["status"] != 0
            or report["vblanks"] != end
            or report["counts"]["no_native"]
            or report["counts"]["low_read_sites"]
        ):
            return {"reason": "incomplete native replay"}
        if enemy:
            log = text.splitlines()
            if not any(line.endswith("pack=cast " + enemy.proof) for line in log):
                return {"reason": "missing enemy ability event"}
            result["proof"] = enemy.proof
        elif ability and args.direct:
            result["proof"] = action_proof(text, ability)
            if ability in RANDOM_ACTIONS and result["proof"]:
                result["resolvedId"] = int(result["proof"].rsplit("=", 1)[1])
        for tick in ticks:
            (folder / f"shot-{tick}.png").replace(directory / f"{tick}.png")
        tmp_result = folder / "result.json"
        tmp_result.write_text(json.dumps(result))
        tmp_result.replace(metadata)
        return result


def validate_fixture(args, route):
    signature = hashlib.sha256(
        (route + ASSIGN + repr((TICKS, PICKS, settings("original")))).encode()
    )
    if getattr(args, "direct", False):
        signature.update((ABILITY_TRACE + ACTION_TRACE + PARTY + APPROACH).encode())
        signature.update(repr((FIELD, ENEMIES)).encode())
    for path in (args.binary, args.binary.with_name("game.so"), args.disc):
        signature.update(bytes.fromhex(digest(path)))
    stamp = args.work / "fixture.sha256"
    if stamp.exists():
        if stamp.read_text() != signature.hexdigest():
            raise ValueError(
                "Changed replay inputs require a fresh validation directory"
            )
        return
    (args.work / "route.txt").write_text(route)
    stamp.write_text(signature.hexdigest())


def unsupported(catalog):
    """Explain USA rows outside g_BattleActionSelection's archive-backed set."""
    # g_BattleSelections, g_BattleItemSelectionRows and BMagic_KaiserBreathLoadDragon.
    callbacks = {
        0: "Empty action slot. The callback delays damage.",
        127: "The callback delays damage.",
        128: "The effect calls the active boss overlay at 0x800c19c4.",
        139: "The effect calls the active boss attack handler.",
        217: "Restore Form uses the party member handler after a dragon transformation.",
    }
    auxiliary = {
        "KAIZAR_D": "KaiserBreath (131) loads this dragon image for Berserk Kaiser.",
        "KAIZAR_F": "KaiserBreath (131) loads this dragon image for Failure Kaiser.",
        "KAIZAR_N": "KaiserBreath (131) loads this dragon image for Wildfire or the default form.",
        "MAGIC002": "No USA ability or item selects callback 2.",
        "MAGIC076": "Shares overlay code with MAGIC077, which the revival abilities select.",
        "MAGIC111": "Hourglass (item 0, index 32) selects callback 119.",
        "MAGIC112": "Shares overlay code with MAGIC080. No USA ability selects this archive.",
    }
    rows = [
        {
            **row,
            "reason": "No BMAGIC archive (0xffff). " + callbacks.get(row["id"], ""),
        }
        for row in catalog["unassigned"]
    ]
    for effect in catalog["effects"]:
        if not effect["abilities"]:
            path = effect["archive"]
            rows.append(
                {
                    "archive": path,
                    "reason": auxiliary.get(
                        Path(path).stem, "No USA ability selects this archive."
                    ),
                }
            )
    return rows


def direct_seed(args):
    """Keep disposable field cards with the direct fixture for motion exports."""
    source = args.validation / "field4x/seed/saves"
    if not (source / "card1.mcr").is_file():
        source = args.validation / "field-matrix/seed/saves"
    target = args.work / "field-seed"
    if args.ids and not any(i in FIELD or i in ENEMIES for i in args.ids):
        return
    if not source.is_dir() and args.index_only:
        return
    for name in ("card1.mcr", "card2.mcr"):
        original = source / name
        card = target / name
        if card.exists():
            if card.read_bytes() != original.read_bytes():
                raise ValueError(
                    "Changed field card requires a fresh validation directory"
                )
        else:
            target.mkdir(exist_ok=True)
            shutil.copyfile(original, card)


def configure():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default=paths.binary(), type=Path)
    parser.add_argument("--validation", type=Path, default=Path("build/validation"))
    parser.add_argument(
        "--output",
        type=Path,
        help="Override the local still and replay evidence folder",
    )
    parser.add_argument("--disc", type=Path)
    parser.add_argument("--jobs", type=int, choices=(1, 2), default=2)
    parser.add_argument("--ids", nargs="+", type=int)
    parser.add_argument(
        "--direct",
        action="store_true",
        help="Verify each assigned ability ID separately",
    )
    parser.add_argument(
        "--index-only", action="store_true", help="Use completed local replays only"
    )
    args = parser.parse_args()
    args.binary = args.binary.resolve()
    args.disc = paths.require_disc(parser, args.disc)
    default = "direct-casts/casts" if args.direct else "casts"
    args.output = (args.output or args.validation / default).resolve()
    if args.direct and args.ids and any(not 0 <= i < 228 for i in args.ids):
        parser.error("Expected USA ability IDs 0 through 227")
    if args.direct and args.output == (args.validation / "casts").resolve():
        parser.error("--direct requires a separate output directory")
    args.work = args.output / "evidence"
    args.work.mkdir(parents=True, exist_ok=True)
    route = ensure_route("yraall-party-shop-battle").read_text()
    prefix, separator, _ = route.partition('step "Boss 001"')
    if not separator:
        raise ValueError("Missing Dauna battle route")
    validate_fixture(args, prefix + COMMAND)
    catalog = json.loads((args.validation / "spells/index.json").read_text())
    effects = catalog["effects"]
    if args.direct:
        direct_seed(args)
        (args.work / "direct").touch()
        args.unsupported = unsupported(catalog)
    args.groups = list(selections(effects, direct=args.direct))
    if args.direct:
        args.actions = {
            row["id"]: {**row, "archive": effect["archive"]}
            for effect in effects
            for row in effect["abilities"]
        }
    return args


def frame(path):
    with Image.open(path) as image:
        if image.size != (320, 240):
            raise ValueError(f"Unexpected cast size for {path}")
        return np.asarray(image.convert("RGB").resize((160, 120)), dtype=np.int16)


def score(pixels, reference):
    # Favor colored particles and bright strokes over fades and UI changes.
    delta = (pixels - reference).max(axis=2)
    delta[17:42, :45] = 0
    delta[16:33, 45:113] = 0
    delta[99:116, 54:106] = 0
    gain = np.clip(delta - 70, 0, 170).astype(float)
    if np.count_nonzero(gain) > gain.size * 0.75:
        return 0
    return float((gain * gain).sum())


def choose(directory, loaded, ticks):
    reference = frame(directory / f"{TICKS[0]}.png")
    ticks = [t for t in ticks[1:] if t > loaded]
    if not ticks:
        raise ValueError("Spell loaded outside the capture window")
    return max(ticks, key=lambda t: score(frame(directory / f"{t}.png"), reference))


def capture(args, group):
    abilities = group["abilities"]
    if args.ids:
        abilities = sorted(abilities, key=lambda row: row["id"] not in args.ids)
    for ability in abilities:
        index = ability["id"]
        enemy = ENEMIES.get(index)
        folder = evidence(args, index)
        # USA ability 80 is field-only (targeting_flags 0x09). The battle
        # menu leaves it disabled even when temporarily assigned to Whelp.
        if args.direct and index == 80:
            continue
        enabled = not args.index_only and (not args.ids or index in args.ids)
        if not enabled and not (folder / "result.json").exists():
            continue
        result = replay(args, index)
        archive = group["archive"]
        details = {}
        if args.direct and index in RANDOM_ACTIONS:
            resolved = result.get("resolvedId")
            if resolved not in RANDOM_ACTIONS[index]:
                continue
            outcome = args.actions[resolved]
            details = {
                "declaredArchive": archive,
                "resolvedId": resolved,
                "resolvedName": outcome["name"],
                "resolvedSelection": outcome["selection"],
            }
            archive = outcome["archive"]
        loaded = archive_tick(result, archive, index in FIELD, enemy)
        if not loaded or (args.direct and not result.get("proof")):
            continue
        if enemy:
            scene, caster, tick = enemy.scene, enemy.caster, enemy.tick
        elif index in FIELD:
            scene, caster, tick = (
                "Yraall",
                "Rei" if index == 64 else "Ryu",
                FIELD[index],
            )
        else:
            scene, caster = "Dauna Mine", "Whelp"
            tick = PICKS.get(index) or choose(folder, loaded, TICKS)
        if args.direct:
            tick = DIRECT_PICKS.get(index, tick)
        if tick <= loaded:
            raise ValueError(f"Chosen frame precedes load for {index}")
        path = f"images/{index:03}.png"
        chosen = folder / f"{tick}.png"
        tmp = (args.output / path).with_suffix(".tmp")
        shutil.copyfile(chosen, tmp)
        tmp.replace(args.output / path)
        return {
            **ability,
            "path": path,
            "tick": tick,
            "loaded": loaded,
            "onsetOnly": False,
            "scene": scene,
            "caster": caster,
            "archive": archive,
            "ids": group["ids"],
            **details,
            **(
                {"sharedIds": group["sharedIds"], "proof": result["proof"]}
                if args.direct
                else {}
            ),
        }
    return None


def main():
    args = configure()
    (args.output / "images").mkdir(exist_ok=True)
    if args.index_only and not (args.work / "000/result.json").is_file():
        raise ValueError("Missing control replay")
    control = replay(args, 0)
    if not archive_tick(control, "BIN/BMAGIC/MAGIC120.EMI"):
        raise ValueError("The unmodified control did not reach Whelp Breath")
    casts = []
    missing = []
    with ThreadPoolExecutor(args.jobs) as pool:
        for group, result in zip(
            args.groups, pool.map(lambda g: capture(args, g), args.groups), strict=True
        ):
            if result:
                casts.append(result)
            else:
                missing.append(
                    {
                        "archive": group["archive"],
                        "ids": group["ids"],
                        "reason": (
                            "Field-only action. The USA battle menu disables this command."
                            if args.direct and group["ids"] == [80]
                            else "No matching cast in the completed replays"
                        ),
                    }
                )
    data = {
        "version": 1,
        "casts": casts,
        "missing": missing,
        "notes": [
            "USA battle replays use temporary skill assignments and increased AP. Field encounters use disposable camp cards. Installed packs and player saves stay untouched.",
            "Only id was cast. Other IDs share that archive and callback. These are selected in-game stills, including impacts and status text.",
            "A missing entry means no suitable verified frame was selected for that action in this encounter.",
            "Nue, Gonghead and Stallion use their own battle AI. The fixtures select the encounter, adjust Ryu’s durability and set the scenario and actor position for Stallion.",
        ],
    }
    if args.direct:
        data["unsupported"] = args.unsupported
        data["notes"][1] = (
            "Each ID has its own action trace and matching effect load. "
            "sharedIds lists the IDs with the same declared archive and callback. "
            "resolvedId identifies a randomized outcome. A selector describes the "
            "intended target group. A target records an individual hit."
        )
    temporary = args.output / "index.json.tmp"
    temporary.write_text(json.dumps(data, indent=2) + "\n")
    temporary.replace(args.output / "index.json")
    print(
        f"{len(casts)} casts covering {sum(len(row['ids']) for row in casts)} ability references"
    )


if __name__ == "__main__":
    main()
