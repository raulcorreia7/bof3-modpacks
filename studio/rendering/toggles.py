"""Compare Enhanced settings with and without the current Revamp edition."""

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

from capture_fields import CONTROL, MANIFEST
from pack_writer import write_pack

from .. import paths
from ..project import indexes
from ..scenes import compare
from .fields import digest, engine_inputs, link_pack
from .routes import ensure_route, route_error

SCENES = {
    "tour": {
        2500: "Camp",
        2700: "Party menu",
        3360: "Woods",
        3900: "Steel Shore",
        4600: "Fishing",
    },
    "movie": {140: "Opening 1", 260: "Opening 2", 440: "Opening 3"},
    "walk": {3263: "Woods walk 1", 3264: "Woods walk 2", 3265: "Woods walk 3"},
    "story": {3500: "Dauna Mine", 7000: "Battle", 7400: "Battle magic"},
}
TOUR = """
wait vblanks 305
hold square for 6
wait vblanks 165
hold triangle for 6
wait vblanks 480
hold right for 103
wait vblanks 1400
"""


def prepare(work):
    mods = work / "mods"
    mods.mkdir(parents=True, exist_ok=True)
    code = (
        CONTROL.replace("2200", "3000").replace("420", "600")
        % "{{47,9,50},{75,12,108},{89,16,36}}"
    )
    write_pack(
        mods / "fieldscan.pk4",
        {"mod.toml": MANIFEST, "scripts/control.luau": code.encode()},
    )
    (work / "tour.txt").write_text(ensure_route("fields").read_text() + TOUR)
    shutil.copyfile(ensure_route("yraall-party-shop-battle"), work / "story.txt")


def snapshot(work, packs, keys):
    manifest = work / "snapshot.json"
    frozen = manifest.exists()
    if frozen:
        selected = json.loads(manifest.read_text())
    else:
        selected = {
            row["file"]: row["sha256"]
            for row in json.loads((packs / "catalog.json").read_text())["packs"]
            if keys.intersection(row["textures"])
        }
    if not selected:
        raise ValueError("The replays matched no Revamp textures")
    for name, checksum in selected.items():
        if Path(name).name != name or not name.endswith(".pk4"):
            raise ValueError(f"Invalid pack name {name}")
        target = work / "mods" / name
        if not frozen:
            shutil.copyfile(packs / name, target)
        if digest(target) != checksum:
            raise ValueError(f"Revamp snapshot mismatch for {name}")
    if not frozen:
        manifest.write_text(json.dumps(selected))
    return [Path(name).stem for name in selected]


def replay(args, folder, route, settings, mods, dump=False):
    saves = folder / "saves"
    if route in ("tour", "walk"):
        shutil.copytree(args.seed, saves)
        mods = ["fieldscan", *mods]
    else:
        saves.mkdir()
    shots = SCENES[route]
    script = "tour" if route in ("tour", "walk") else "story"
    options = dict(settings)
    command = [
        args.binary,
        "--headless",
        "--fast-cd-load",
        "--mods-dir",
        args.work / "mods",
        "--input",
        args.work / f"{script}.txt",
        "--out",
        folder,
        "--frames",
        str(max(shots) + 50),
        "--shot",
        ",".join(map(str, shots)),
    ]
    if dump:
        command.extend(["--dump-textures", folder / "keys"])
    if size := options.pop("size", None):
        command.extend(["--shot-present", size])
    command.extend(["--internal-res", options.pop("internal_res", "4")])
    for key, value in options.items():
        command.extend(["--set", f"video.{key}={value}"])
    for mod in mods:
        command.extend(["--mod", mod])
    env = dict(
        os.environ,
        BOF3_SAVE_DIR=str(saves),
        XDG_CONFIG_HOME=str(folder),
        SDL_VIDEO_DRIVER="offscreen",
        SDL_AUDIO_DRIVER="dummy",
    )
    proc = subprocess.run(
        [*command, args.disc], env=env, capture_output=True, timeout=180, check=False
    )
    if proc.returncode:
        if (folder / "log.txt").exists():
            print((folder / "log.txt").read_text()[-500:])
        raise RuntimeError(
            f"{settings} exit {proc.returncode} {(proc.stdout + proc.stderr)[-500:]!r}"
        )
    report = json.loads((folder / "report.json").read_text())
    ticks = [row["vblank"] for row in report["artifacts"]["shots"]]
    if (
        report["reason"] != "frames reached"
        or ticks != list(shots)
        or route_error((folder / "log.txt").read_text(), report)
    ):
        raise ValueError(f"Incomplete replay for {settings}, {route}")
    return report["images"]


class BlankFrame(ValueError):
    """The renderer completed a replay but returned black pixels."""


def store_frame(folder, output, tick, expected_size):
    shot = folder / f"shot-{tick}.png"
    with Image.open(shot) as im:
        if not im.convert("RGB").getbbox():
            raise BlankFrame(tick)
        if expected_size and expected_size != f"{im.width}x{im.height}":
            raise ValueError("Enhanced returned the wrong presentation size")
        size = im.size
    path = f"images/{digest(shot)}.png"
    shot.replace(output / path)
    return path, size


def frame_paths(records):
    return {row[k] for row in records for k in ("left", "right")}


def valid_frame(folder, name):
    if not isinstance(name, str) or not re.fullmatch(r"images/[a-f0-9]{64}\.png", name):
        return False
    path = folder / name
    return path.is_file() and not path.is_symlink() and digest(path) == path.stem


def publish_frames(source, dest):
    index = json.loads((source / "index.json").read_text())
    paths = frame_paths(index["records"])
    if not paths or not all(valid_frame(source, name) for name in paths):
        raise ValueError("Incomplete toggle sweep")
    (dest / "images").mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory(dir=dest) as temp:
        for name in sorted(paths):
            if not valid_frame(dest, name):
                link_pack(source / name, Path(temp))
                (Path(temp) / Path(name).name).replace(dest / name)
    write_index(dest, index)
    for path in (dest / "images").glob("*.png"):
        name = path.relative_to(dest).as_posix()
        if name not in paths and valid_frame(dest, name):
            path.unlink()


def capture(args, job):
    route, revamp, settings = job
    token = json.dumps([args.version, job], sort_keys=True).encode()
    record = args.work / (hashlib.sha256(token).hexdigest() + ".json")
    if record.exists():
        try:
            result = json.loads(record.read_text())
            frames = result["frames"]
            if (
                not route_error("\n".join(result["log"]))
                and set(frames) == set(map(str, SCENES[route]))
                and all(valid_frame(args.output, frame[0]) for frame in frames.values())
            ):
                return result
        except (ValueError, KeyError, TypeError, IndexError):
            pass
    with tempfile.TemporaryDirectory(dir=args.work) as tmp:
        folder = Path(tmp)
        timeline = replay(args, folder, route, settings, args.mods if revamp else [])
        log = (folder / "log.txt").read_text()
        active = "Using replacement texture" in log
        if revamp and settings == BASE and not active:
            raise ValueError("No replacement loaded")
        frames = {
            str(tick): store_frame(folder, args.output, tick, settings.get("size"))
            for tick in SCENES[route]
        }
        result = {
            "frames": frames,
            "timeline": timeline,
            "replacements": active,
            "settings": settings,
            "log": log.splitlines()[-8:],
        }
        record.write_text(json.dumps(result))
        print(route, revamp, settings, flush=True)
        return result


BASE = {"texture_scale": "4x", "texture_policy": "all", "widescreen": "off"}
OUTPUT = dict(BASE, size="1600x900")


def configure():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default=paths.binary(), type=Path)
    parser.add_argument("--validation", type=Path, default=Path("build/validation"))
    parser.add_argument(
        "--publish",
        type=Path,
        metavar="PROJECT",
        help="Install only verified frame pairs and their index",
    )
    parser.add_argument("--seed", type=Path)
    parser.add_argument(
        "--packs", type=Path, default=paths.studio_root() / "editions/revamp/packs"
    )
    parser.add_argument("--disc", type=Path)
    parser.add_argument("--jobs", type=int, choices=range(1, 4), default=3)
    args = parser.parse_args()
    args.binary = args.binary.resolve()
    args.output = args.validation.resolve() / "toggles"
    if not args.seed:
        args.seed = args.validation / "field4x/seed/saves"
        if not (args.seed / "card1.mcr").is_file():
            args.seed = args.validation / "field-matrix/seed/saves"
    args.disc = paths.require_disc(parser, args.disc)
    inputs = engine_inputs(args.binary, args.disc)
    for path in (
        args.packs / "catalog.json",
        args.seed / "card1.mcr",
        args.seed / "card2.mcr",
        ensure_route("fields"),
        ensure_route("yraall-party-shop-battle"),
    ):
        inputs[path.name] = digest(path)
    stamp = hashlib.sha256(
        json.dumps([inputs, BASE, TOUR, CONTROL], sort_keys=True).encode()
    ).hexdigest()
    args.work = args.validation.resolve() / "toggles-work" / stamp
    (args.output / "images").mkdir(parents=True, exist_ok=True)
    prepare(args.work)
    keys = set()
    if not (args.work / "snapshot.json").exists():
        for route in ("tour", "story"):
            with tempfile.TemporaryDirectory(dir=args.work) as tmp:
                replay(args, Path(tmp), route, BASE, [], dump=True)
                keys.update(p.stem for p in (Path(tmp) / "keys").glob("*.bin"))
    args.mods = snapshot(args.work, args.packs, keys)
    args.version = [
        stamp,
        digest(args.work / "snapshot.json"),
        digest(args.work / "mods/fieldscan.pk4"),
    ]
    return args


# First choice is the control. Values mirror Enhanced's display and scene settings.
OPTIONS = {
    "Lighting": {
        "radiance_cascades": "off low high",
        "soft_shadows": "off low high",
        "light_intensity": "65 25 200",
        "light_reach": "80 25 150",
        "shadow_strength": "80 25 175",
        "ambient_occlusion": "false true",
        "rim_lighting": "false true",
        "light_shafts": "false true",
        "environment_light": "false true",
    },
    "Output": {
        "present_shader": "nearest bicubic sharp_bilinear bilinear pixel_art_aa lanczos cas fsr1",
        "post_aa": "off fxaa smaa",
        "display_effect": "off crt selective_glow crt_heavy ntsc lcd ntsc_crt ntsc_crt_heavy cool_shadows",
        "aspect": "console display integer fill crop_16_9",
    },
    "Filters": {
        "tex_3d_filter": "nearest bilinear sharp_bilinear pixel_art_aa",
        "aa_mode": "off msaa_2x msaa_4x ssaa_2x",
        "texture_policy": "all polys_only sprites_only smart",
        "texture_scale": "4x off 2x 8x 16x",
    },
    "Atmosphere": {
        "ambient_particles": "false true",
        "water_effects": "false true",
        "footstep_particles": "false true",
        "mist": "false true",
        "scene_detail": "false true",
        "day_night_cycle": "off dawn day dusk night fast slow golden",
        "weather": "off fireflies rain snow leaves",
    },
    "Color": {
        "color_grade": "off gold cool rich pastel",
        "dither": "auto off on deband",
        "color_24bit": "false true",
        "chroma_smooth": "false true",
        "flash_reduction": "false true",
    },
    "Geometry": {
        "precise_geometry": "false true",
        "motion_interpolation": "off standard smooth fluid",
        "widescreen": "off auto 16_10 16_9 18_9 21_9",
        "internal_res": "4 0 1 2 3 5 6 7 8",
    },
    "Presets": {
        "scene_preset": "vanilla crisp_hd hd2d_warm",
        "look_preset": "vanilla enhanced smooth steam_deck modern_hd",
    },
}
NOTES = {
    "light_intensity": "High radiance on both sides.",
    "light_reach": "High radiance on both sides.",
    "shadow_strength": "High shadows on both sides.",
    "chroma_smooth": "Applies to 24-bit video. See the opening movie for active examples.",
    "flash_reduction": "The flash reduction overlay is drawn by the interactive UI. Headless frames cannot verify its effect.",
    "motion_interpolation": "Precise geometry enabled. A single tick cannot measure interpolation between frames.",
    "scene_preset": "Scene preset controls multiple effects.",
    "look_preset": "The look preset may override rendering and texture settings.",
    "texture_scale": "The authored replacements target 4×.",
    "internal_res": "Zero selects automatic resolution.",
}


def context(group, field):
    if field in ("light_intensity", "light_reach"):
        return dict(BASE, radiance_cascades="high")
    if field == "shadow_strength":
        return dict(BASE, soft_shadows="high")
    if field == "motion_interpolation":
        return dict(OUTPUT, precise_geometry="true")
    if group in ("Presets", "Output") or field in (
        "aa_mode",
        "widescreen",
        "chroma_smooth",
        "dither",
    ):
        return OUTPUT
    return BASE


def routes(field, group, revamp):
    yield "tour"
    if field in ("motion_interpolation", "footstep_particles", "precise_geometry"):
        yield "walk"
    if field in ("radiance_cascades", "present_shader", "soft_shadows") or (
        revamp and group in ("Color", "Presets", "Lighting")
    ):
        yield "story"


def comparisons():
    for route in ("tour", "story"):
        for options, note in [
            (BASE, ""),
            (dict(BASE, radiance_cascades="high"), "High radiance enabled."),
        ]:
            yield (
                ("Art", "revamp", "off", "on", note),
                (route, False, options),
                (route, True, options),
            )
    yield (
        (
            "Color",
            "chroma_smooth",
            "false",
            "true",
            "Opening movie decoded from the disc.",
        ),
        ("movie", False, OUTPUT),
        ("movie", False, dict(OUTPUT, chroma_smooth="true")),
    )
    for group, fields in OPTIONS.items():
        for field, values in fields.items():
            yield from variants(group, field, values)


def variants(group, field, values):
    before, *choices = values.split()
    fixed = context(group, field)
    left = dict(fixed, **{field: before}) if group == "Presets" else fixed
    art = (True, False) if group in ("Lighting", "Filters", "Output") else (True,)
    for revamp in art:
        for after in choices:
            info = group, field, before, after, NOTES.get(field, "")
            right = dict(fixed, **{field: after})
            for route in routes(field, group, revamp):
                yield info, (route, revamp, left), (route, revamp, right)


def key(job):
    return json.dumps(job, sort_keys=True)


def measure(output, left, right):
    a, size_a = left
    b, size_b = right
    if tuple(size_a) != tuple(size_b):
        return None, None, "resized"
    if a == b:
        return 0, 0, "identical"
    changed, peak, _ = compare(output / a, output / b)
    return changed, peak, "changed" if peak else "identical"


LABELS = {
    "revamp": "Revamp artwork",
    "aa_mode": "Geometry anti-aliasing",
    "post_aa": "Post anti-aliasing",
    "tex_3d_filter": "3D texture filter",
    "color_24bit": "24-bit color",
    "internal_res": "Internal resolution",
    "day_night_cycle": "Day and night",
    "present_shader": "Output filter",
}


def rows(output, info, route, revamp, left, right):
    if not left["timeline"] or left["timeline"] != right["timeline"]:
        raise ValueError(f"Unmatched image loads for {info}")
    group, field, before, after, note = info
    if revamp and not right["replacements"]:
        note += " Revamp selected. No replacement texture loaded on the right."
    if revamp and field != "revamp" and not left["replacements"]:
        note += " No replacement texture loaded on the left."
    setting = "studio.revamp" if field == "revamp" else "video." + field
    label = LABELS.get(field, field.replace("_", " ").capitalize())
    if field == "revamp" and note:
        label += " with radiance"
    for tick, scene in SCENES[route].items():
        # Stock spell shards vary at this tick even with identical image loads.
        if tick == 7400 and not (left["replacements"] and right["replacements"]):
            continue
        a = left["frames"][str(tick)]
        b = right["frames"][str(tick)]
        changed, peak, status = measure(output, a, b)
        yield {
            "group": group,
            "setting": setting,
            "label": label,
            "before": before,
            "after": after,
            "scene": scene,
            "tick": tick,
            "left": a[0],
            "leftSize": a[1],
            "right": b[0],
            "rightSize": b[1],
            "changed": changed,
            "peak": peak,
            "status": status,
            "note": note.strip(),
            "revamp": revamp,
        }


def publish(output, records, omitted=()):
    notes = [
        "Matched USA replays at the same video tick and disc image loads. Revamp selects texture packs without a profile.",
        "Controls use 4× internal resolution, 4× texture scale and all textures unless stated. Presets can override these settings.",
        "Output filters, framing, anti-aliasing, motion smoothing, dithering, chroma and presets use 1600 × 900 presentation frames. Other comparisons use internal frames.",
        "Change counts RGB pixels across the entire frame, including bars. Peak is the largest channel difference out of 255.",
        "Battle magic omits stock comparisons. The spell animation varied between repeated stock captures at tick 7400.",
        "A matching still is evidence only for that tick. Window mode, frame pacing, diagnostics and HUD placement are outside this test.",
    ]
    if omitted:
        notes.append(
            "Black captures excluded from this run for "
            + ", ".join(sorted(omitted))
            + "."
        )
    write_index(output, {"version": 1, "records": records, "notes": notes})


def write_index(output, index):
    indexes.write(output / "index.json", index)


def main():
    args = configure()
    pairs = list(comparisons())
    jobs = {key(j): j for _, left, right in pairs for j in (left, right)}
    records = []
    omitted = set()
    with ThreadPoolExecutor(args.jobs) as pool:
        results = {k: pool.submit(capture, args, j) for k, j in jobs.items()}
        for info, left, right in pairs:
            try:
                a, b = results[key(left)].result(), results[key(right)].result()
            except BlankFrame as exc:
                omitted.add(f"{info[1]}={info[3]} ({right[0]}, tick {exc})")
                continue
            records.extend(rows(args.output, info, right[0], right[1], a, b))
    publish(args.output, records, omitted)
    if args.publish:
        publish_frames(args.output, args.publish.resolve() / "toggles")
    for issue in sorted(omitted):
        print(f"Skipped black capture for {issue}")
    print(f"{len(records)} comparisons from {len(jobs)} replays")


if __name__ == "__main__":
    main()
