"""Record real, synchronized spell casts from the verified still fixtures."""

import argparse
import hashlib
import json
import os
import re
import subprocess
import tempfile
import wave
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path

from PIL import Image

from .. import paths
from .casts import ENEMIES, FIELD, action_proof, archive_tick, setup_battle
from .comparison import settings
from .fields import digest, engine_inputs, link_pack
from .routes import route_error
from .story import texture_packs

# Match the console's first VBlank and integer audio boundaries in spu/audio.cpp.
CLOCK = 53_693_175
LINE = 3413
LINES = 263
STRIDE = 2
FRAMES = 270
PERIOD = LINE * LINES * STRIDE
VARIANTS = ("original", "revamp")
FINISHED = json.loads((paths.STUDIO_DIR / "cast_windows.json").read_text())


def samples(tick):
    if tick < 0:
        raise ValueError("Invalid VBlank")
    if tick == 0:
        return 0
    return 44100 * (240 + (tick - 1) * LINES) * LINE // CLOCK


def window(row):
    # Include the exact reviewed still even when it falls on an odd frame.
    start = row["loaded"] - 60
    start -= (start - row["tick"]) % STRIDE
    if "proof" in row:
        # spell_timing observes the battle's own end-of-effect transition.
        # The next turn can begin 28 VBlanks later. Leave a four-blank guard.
        duration = FINISHED.get(str(row["id"]))
        if not duration:
            raise ValueError(f"No measured end for direct cast {row['id']}")
        stop = row["loaded"] + duration + 24
        stop -= (stop - start) % STRIDE
    else:
        stop = start + FRAMES * STRIDE
    ticks = range(start, stop, STRIDE)
    if start <= 0 or row["tick"] not in ticks:
        raise ValueError(f"No reviewed frame in cast {row['id']}")
    return ticks


def report_end(row, ticks):
    # A reply banner can precede its archive load by 18 VBlanks. Record the
    # load in the event log even when only the banner enters the last frame.
    return ticks.stop + (20 if "proof" in row else 2)


def validate(work, row, ticks, packs):
    report = json.loads((work / "report.json").read_text())
    log = (work / "log.txt").read_text()
    enemy = ENEMIES.get(row["id"])
    if enemy and any(
        line.endswith("pack=cast " + enemy.proof) for line in log.splitlines()
    ):
        report["proof"] = enemy.proof
    if "proof" in row:
        action = report.get("proof") if enemy else action_proof(log, row["id"])
        if not action or action != row["proof"]:
            raise ValueError(f"Unverified action for cast {row['id']}")
    loaded = archive_tick(report, row["archive"], row["id"] in FIELD, enemy)
    enabled = set(re.findall(r"mods\s+(\S+) enabled", log))
    if (
        loaded != row["loaded"]
        or report["vblanks"] != report_end(row, ticks)
        or report["status"] != 0
        or report["counts"]["no_native"]
        or report["counts"]["low_read_sites"]
        or route_error(log, report)
        or enabled != {"cast", *(p.stem for p in packs)}
        or ("Using replacement texture" in log) != bool(packs)
        or [s["vblank"] for s in report["artifacts"]["shots"]] != list(ticks)
    ):
        raise ValueError(
            f"Unverified replay for {row['id']} (loaded {loaded}, {len(enabled)} mods)"
        )
    with wave.open(str(work / "track.wav")) as audio:
        if (
            audio.getframerate() != 44100
            or audio.getnchannels() != 2
            or audio.getsampwidth() != 2
            or audio.getnframes() != samples(report["vblanks"])
        ):
            raise ValueError("Unexpected SPU recording length or format")
        start = samples(ticks.start)
        audio.setpos(start)
        # A truncated WAV can retain a valid header. Check through the final
        # recorded VBlank, then hash only the interval sent to FFmpeg.
        count = audio.getnframes() - start
        tail = audio.readframes(count)
        if len(tail) != count * 4:
            raise ValueError("Incomplete SPU recording")
        pcm = tail[: (samples(ticks.stop) - start) * 4]
    return {"events": report["images"], "pcm": hashlib.sha256(pcm).hexdigest()}


def encode(work, ticks):
    for i, tick in enumerate(ticks):
        (work / f"shot-{tick}.png").rename(work / f"{i:04}.png")
    trim = f"atrim=start_sample={samples(ticks.start)}:end_sample={samples(ticks.stop)}"
    path = work / "clip.webm"
    subprocess.run(
        [
            "ffmpeg",
            "-v",
            "error",
            "-threads",
            "2",
            "-framerate",
            f"{CLOCK}/{PERIOD}",
            "-i",
            work / "%04d.png",
            "-i",
            work / "track.wav",
            "-filter:a",
            trim + ",asetpts=PTS-STARTPTS",
            "-c:v",
            "libvpx-vp9",
            "-lossless",
            "1",
            "-speed",
            "4",
            "-row-mt",
            "1",
            "-threads",
            "3",
            "-pix_fmt",
            "gbrp",
            "-g",
            "24",
            "-c:a",
            "libopus",
            "-b:a",
            "160k",
            path,
        ],
        check=True,
        timeout=600,
    )
    streams = json.loads(
        subprocess.check_output(
            [
                "ffprobe",
                "-v",
                "error",
                "-count_packets",
                "-show_streams",
                "-of",
                "json",
                path,
            ],
            timeout=30,
        )
    )["streams"]
    if (
        [s["codec_name"] for s in streams] != ["vp9", "opus"]
        or int(streams[0]["nb_read_packets"]) != len(ticks)
        or int(streams[1]["nb_read_packets"]) <= 0
    ):
        raise ValueError("Incomplete encoded video or audio stream")
    return path


def fingerprint(data):
    return hashlib.sha256(json.dumps(data, sort_keys=True).encode()).hexdigest()


def cached(target, stamp):
    """Reuse a recording only when inputs, proof, video and reviewed PNG agree."""
    try:
        proof = json.loads(target.with_suffix(".json").read_text())
        if not isinstance(proof, dict):
            return None
        checksum = proof.pop("checksum", None)
        if (
            proof.get("inputs") == stamp
            and checksum == fingerprint(proof)
            and proof.get("sha256") == digest(target)
            and proof.get("image") == digest(target.with_suffix(".png"))
        ):
            return {**proof, "checksum": checksum}
    except (FileNotFoundError, UnicodeDecodeError, json.JSONDecodeError):
        return None
    return None


def render(args, row, mode):
    ability = row["id"]
    folder = args.output if mode == "original" else args.output / mode
    folder.mkdir(exist_ok=True)
    name = f"{ability:03}"
    target = folder / f"{name}.webm"
    metadata = folder / f"{name}.json"
    ticks = window(row)
    packs = args.packs[mode]
    with tempfile.TemporaryDirectory(dir=folder) as temp:
        work = Path(temp)
        route, mods, _ = setup_battle(args, ability, work)
        inputs = [
            args.signatures[mode],
            digest(route),
            digest(mods / "cast.pk4"),
            row,
            (ticks.start, ticks.stop, ticks.step),
        ]
        reference = args.validation / "casts" / row["path"]
        if mode == "original":
            inputs.append(digest(reference))
        inputs.extend(digest(p) for p in sorted((work / "saves").glob("*.mcr")))
        stamp = fingerprint(inputs)
        if previous := cached(target, stamp):
            return previous
        options = ["--mod", "cast"]
        for path in sorted(packs):
            link_pack(path, mods)
            options.extend(["--mod", path.stem])
        env = dict(
            os.environ,
            XDG_CONFIG_HOME=str(work),
            XDG_CACHE_HOME=str(work),
            BOF3_SAVE_DIR=str(work / "saves"),
            SDL_VIDEO_DRIVER="offscreen",
            SDL_AUDIO_DRIVER="dummy",
        )
        command = [
            args.binary,
            "--headless",
            "--fast-cd-load",
            *settings(mode),
            "--mods-dir",
            mods,
            *options,
            "--input",
            route,
            "--frames",
            str(report_end(row, ticks)),
            "--shot",
            ",".join(map(str, ticks)),
            "--audio-out",
            work / "track.wav",
            "--out",
            work,
            args.disc,
        ]
        run = subprocess.run(
            command, env=env, capture_output=True, timeout=480, check=False
        )
        if run.returncode:
            raise RuntimeError(
                f"Replay returned {run.returncode}: {run.stderr[-480:]!r}"
            )
        proof = validate(work, row, ticks, packs)
        video = encode(work, ticks)
        # Compare the exact reviewed tick in the decoded clip to the raw renderer.
        frame = ticks.index(row["tick"])
        with Image.open(work / f"{frame:04}.png") as source:
            pixels = source.convert("RGB").tobytes()
            expected = (320, 240) if mode == "original" else (1280, 960)
            if source.size != expected or not any(pixels):
                raise ValueError(f"Unexpected renderer output {source.size}")
        if mode == "original":
            with Image.open(reference) as still:
                if still.size != expected or still.convert("RGB").tobytes() != pixels:
                    raise ValueError("Legacy video differs from the verified still")
        decoded = subprocess.check_output(
            [
                "ffmpeg",
                "-v",
                "error",
                "-threads",
                "2",
                "-i",
                video,
                "-vf",
                f"select=eq(n\\,{frame})",
                "-frames:v",
                "1",
                "-pix_fmt",
                "rgb24",
                "-f",
                "rawvideo",
                "-",
            ],
            timeout=60,
        )
        if pixels != decoded:
            raise ValueError("Lossless video changed renderer colors")
        (work / f"{frame:04}.png").replace(target.with_suffix(".png"))
        result = dict(
            proof,
            inputs=stamp,
            sha256=digest(video),
            image=digest(target.with_suffix(".png")),
            firstTick=ticks.start,
            stride=STRIDE,
            frames=len(ticks),
            fps=CLOCK / PERIOD,
            id=ability,
            loaded=row["loaded"],
            tick=row["tick"],
            archive=row["archive"],
        )
        if "proof" in row:
            result["proof"] = row["proof"]
        result["checksum"] = fingerprint(result)
        (work / "proof.json").write_text(json.dumps(result, sort_keys=True))
        video.replace(target)
        (work / "proof.json").replace(metadata)
        return result


def compare(args, row):
    reference = render(args, row, "original")
    if args.original_only:
        return
    other = render(args, row, "revamp")
    if any(reference[k] != other[k] for k in ("events", "pcm")):
        raise ValueError("Event or audio divergence across renderers")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default=paths.binary(), type=Path)
    parser.add_argument("--root", type=Path, default=paths.studio_root())
    parser.add_argument("--validation", type=Path, default=Path("build/validation"))
    parser.add_argument("--disc", type=Path)
    parser.add_argument("--ids", nargs="+", type=int)
    parser.add_argument("--jobs", type=int, default=2, choices=range(1, 7))
    parser.add_argument("--original-only", action="store_true")
    args = parser.parse_args()
    args.binary = args.binary.resolve()
    args.disc = paths.require_disc(parser, args.disc)
    args.validation = args.validation.resolve()
    args.output = args.validation / "clips"
    args.output.mkdir(exist_ok=True)
    args.work = args.validation / "casts/evidence"
    casts = json.loads((args.validation / "casts/index.json").read_text())["casts"]
    selected = [c for c in casts if not args.ids or c["id"] in args.ids]
    if not selected or (args.ids and set(args.ids) != {c["id"] for c in selected}):
        parser.error("Choose primary ability IDs from the casts index")
    modes = VARIANTS[:1] if args.original_only else VARIANTS
    args.packs = {mode: texture_packs(args.root, mode) for mode in modes}
    common = engine_inputs(args.binary, args.disc)
    common["clips.py"] = digest(Path(__file__))
    args.signatures = {
        m: [common, settings(m), {path.name: sha for path, sha in packs.items()}]
        for m, packs in args.packs.items()
    }
    failed = []
    with ThreadPoolExecutor(max_workers=args.jobs) as pool:
        tasks = {pool.submit(compare, args, c): c["id"] for c in selected}
        for job in as_completed(tasks):
            ability = tasks[job]
            error = job.exception()
            if error is None:
                print(f"{ability:03} verified", flush=True)
            else:
                print(f"{ability:03} {error}", flush=True)
                failed.append(ability)
    if failed:
        raise SystemExit(f"Unverified casts {sorted(failed)}")


if __name__ == "__main__":
    main()
