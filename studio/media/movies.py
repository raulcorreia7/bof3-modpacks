"""Private USA opening movie review, lossless editing and Enhanced cook.

Run from mods with ffmpeg and ffprobe. Use --disc or BOF3_DISC to verify.
Use --anime in the ComfyUI environment for the optional learned restoration.
Repack a 4:3 edit at 30 or 60 fps with --edit MOVIE NEW_OUTPUT_DIRECTORY.
The game always plays XA sound from the disc.
"""

import argparse
import json
import os
import subprocess
import tempfile
from fractions import Fraction
from pathlib import Path

from pack_writer import write_pack

from ..paths import disc as resolve_disc
from ..paths import studio_root
from ..processing.networks import MODELS, Network

FRAMES = 231
FPS = 30
SIZE = (320, 240)
MASTER = "work/t2-prepared/fmv/capcom30.mkv"
TIERS = (720, 1080, 1440)
END = bytes.fromhex("000001b7")
FILTERS = {
    "faithful": "scale=1280:960:flags=bicubic+accurate_rnd:param0=0:param1=0.5",
    "detail": "deblock=filter=weak:block=8:alpha=0.045:beta=0.025:gamma=0.025:delta=0.025,scale=1280:960:flags=spline+accurate_rnd,cas=strength=0.45",
}
DESCRIPTIONS = {
    "original": "Unfiltered 320 × 240 source with nearest-neighbor display. The browser uses a VP9 preview.",
    "faithful": "Bicubic 4× with a gently defined edge. All 231 source frames keep their original timing.",
    "detail": "Light block reduction, spline scaling and adaptive sharpening for the logo and particle edges.",
    "anime": "ComfyUI RealESRGAN Anime 6B mixed with bicubic to preserve the glow and original colors.",
}
CUES = [
    (0, 1.9, "Blue particles gather in the dark."),
    (1.9, 3.8, "Green light flashes across the screen."),
    (3.8, 5.3, "The Capcom logo comes into focus."),
    (5.3, 7.7, "The background brightens, then fades."),
]


def ffmpeg(*args):
    subprocess.run(
        [
            "ffmpeg",
            "-nostdin",
            "-v",
            "error",
            "-threads",
            "3",
            "-filter_threads",
            "3",
            *args,
        ],
        check=True,
    )


def check_source(path, *, native=False):
    """Reject retimed edits instead of cropping, padding or truncating frames."""
    data = json.loads(
        subprocess.check_output(
            [
                "ffprobe",
                "-v",
                "error",
                "-show_streams",
                "-show_entries",
                "frame=media_type,best_effort_timestamp_time",
                "-count_frames",
                "-of",
                "json",
                path,
            ]
        )
    )
    (video,) = [s for s in data["streams"] if s["codec_type"] == "video"]
    audio = [s for s in data["streams"] if s["codec_type"] == "audio"]
    try:
        fps = Fraction(video["avg_frame_rate"])
        pts = [
            float(row["best_effort_timestamp_time"])
            for row in data["frames"]
            if row["media_type"] == "video"
        ]
    except (ValueError, KeyError, ZeroDivisionError) as error:
        raise ValueError(f"Missing video timestamps in {path}") from error
    width, height = video["width"], video["height"]
    if (
        width * 3 != height * 4
        or video.get("sample_aspect_ratio", "1:1") not in {"1:1", "N/A"}
        or fps not in (30, 60)
        or len(pts) != int(video["nb_read_frames"])
        or len(pts) * FPS != FRAMES * fps
        or any(abs(t - i / float(fps)) > 0.001 for i, t in enumerate(pts))
    ):
        raise ValueError(
            f"Expected 231 or 462 square-pixel 4:3 frames at 30 or 60 fps in {path}"
        )
    if native and (
        (width, height) != SIZE
        or fps != FPS
        or video["codec_name"] != "ffv1"
        or len(audio) != 1
        or (audio[0]["codec_name"], audio[0]["sample_rate"], audio[0]["channels"])
        != ("flac", "37800", 2)
    ):
        raise ValueError(f"Expected the extracted FFV1 + FLAC master in {path}")


def opening_stream(path, height):
    """Check the elementary stream against Enhanced's opening decoder contract."""
    if path.stat().st_size > 64 * 1024**2:
        raise ValueError(f"{height}p opening exceeds 64 MiB")
    data = path.read_bytes()
    if not data.endswith(END):
        data += END
    # MPEG-1 packs width and height in 12 bits each, then square pixels and 60 Hz.
    geometry = ((height * 4 // 3) << 12 | height).to_bytes(3, "big") + b"\x18"
    sequence = b"\0\0\1\xb3"
    if (
        len(data) > 64 * 1024**2
        or not data.startswith(sequence + geometry)
        or data.count(sequence) != data.count(sequence + geometry)
        or data.count(END) != 1
    ):
        raise ValueError(f"Invalid {height}p MPEG-1 sequence")
    picture = b"\0\0\1\0"
    start = data.find(picture)
    count = 0
    while start >= 0:
        if start + 8 > len(data):
            raise ValueError("Incomplete MPEG-1 picture")
        kind = (data[start + 5] >> 3) & 7
        if kind != 1 and (kind != 2 or not count):
            raise ValueError("Expected I/P pictures starting with an I frame")
        count += 1
        start = data.find(picture, start + 4)
    if count != FRAMES * 2:
        raise ValueError(f"Expected {FRAMES * 2} pictures, found {count}")
    return data


def cook(source, output):
    """Encode video-only MPEG-1. Enhanced plays the disc's XA sound separately."""
    check_source(source)
    entries = {
        "mod.toml": b'api_version = 1\nid = "remaster-opening"\nname = "Opening restoration"\nversion = "1.0.0"\n'
    }
    with tempfile.TemporaryDirectory(dir=output.parent) as temp:
        for height in TIERS:
            name = "opening.mpg" if height == 1080 else f"opening-{height}.mpg"
            path = Path(temp) / name
            scale = f"scale={height * 4 // 3}:{height}:flags=lanczos+accurate_rnd"
            ffmpeg(
                "-i",
                source,
                "-map",
                "0:v:0",
                "-vf",
                f"{scale}:out_color_matrix=bt601:out_range=tv,setsar=1,fps=60",
                "-c:v",
                "mpeg1video",
                "-pix_fmt",
                "yuv420p",
                "-bf",
                "0",
                "-g",
                "15",
                "-q:v",
                "2",
                "-threads",
                "3",
                "-f",
                "mpeg1video",
                path,
            )
            entries[f"media/movies/{name}"] = opening_stream(path, height)
        staged = Path(temp) / output.name
        write_pack(staged, entries)
        staged.rename(output)


def learned(source, work):
    """Keep the original broad shading and use a conservative amount of learned detail."""
    from PIL import Image

    model = Network("anime")
    raw = work / "raw-%04d.png"
    ffmpeg("-i", source, "-map", "0:v:0", "-fps_mode", "passthrough", raw)
    for i in range(1, FRAMES + 1):
        with Image.open(work / f"raw-{i:04d}.png") as image:
            original = image.convert("RGB")
        result = model.render({i: original}, "movie", False)[i]
        base = original.resize(result.size, Image.Resampling.BICUBIC)
        Image.blend(base, result, 0.65).save(
            work / f"frame-{i:04d}.png", compress_level=1
        )


def restore(source, output, mode):
    with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
        if mode == "anime":
            learned(source, Path(tmp))
            inputs = [
                "-framerate",
                "30",
                "-i",
                Path(tmp) / "frame-%04d.png",
                "-i",
                source,
                "-map",
                "0:v",
                "-map",
                "1:a",
            ]
            effects = "scale=out_color_matrix=bt601:out_range=tv"
        else:
            inputs = ["-i", source, "-map", "0:v:0", "-map", "0:a:0"]
            effects = FILTERS[mode]
        ffmpeg(
            *inputs,
            "-vf",
            f"{effects},format=yuv444p,setsar=1",
            "-colorspace",
            "smpte170m",
            "-color_range",
            "tv",
            "-c:v",
            "ffv1",
            "-level",
            "3",
            "-threads",
            "4",
            "-c:a",
            "copy",
            output,
        )


def proxy(master, out):
    # Video only. All variants follow the same catalog proxy's original audio clock.
    ffmpeg(
        "-i",
        master,
        "-an",
        "-c:v",
        "libvpx-vp9",
        "-pix_fmt",
        "yuv420p",
        "-row-mt",
        "1",
        "-cpu-used",
        "4",
        "-threads",
        "4",
        "-g",
        "15",
        "-crf",
        "13",
        "-b:v",
        "0",
        out,
    )
    check_source(out)


def subtitles(cues):
    def stamp(t):
        return f"00:00:{t:06.3f}"

    return "WEBVTT\n\n" + "".join(
        f"{stamp(a)} --> {stamp(b)}\n{text}\n\n" for a, b, text in cues
    )


def timeline(source, output):
    """16 source thumbnails and a peak envelope aligned to the picture timeline."""
    import numpy as np

    ffmpeg(
        "-i",
        source,
        "-vf",
        r"select=not(mod(n\,15)),scale=120:90,tile=16x1",
        "-frames:v",
        "1",
        output / "strip.png",
    )
    samples = subprocess.check_output(
        [
            "ffmpeg",
            "-v",
            "error",
            "-i",
            source,
            "-vn",
            "-ac",
            "1",
            "-ar",
            "12000",
            "-f",
            "s16le",
            "-",
        ]
    )
    bins = FRAMES * 4
    mono = np.frombuffer(samples, dtype="<i2").astype(np.int32)
    padded = np.zeros(bins * 100, np.int32)
    padded[: min(len(mono), len(padded))] = mono[: len(padded)]
    peaks = np.abs(padded.reshape(bins, 100)).max(axis=1)
    return (peaks * 100 // max(1, int(peaks.max()))).tolist()


def build(root, output, *, anime=False):
    source = root / MASTER
    check_source(source, native=True)
    output.mkdir(parents=True)
    ffmpeg("-i", source, "-vn", "-c:a", "copy", output / "opening.flac")
    modes = [*FILTERS]
    if anime:
        modes.append("anime")
    variants = [
        {
            "id": "original",
            "video": "catalog/capcom30.webm",
            "master": MASTER,
            "description": DESCRIPTIONS["original"],
        }
    ]
    for mode in modes:
        print(f"Restoring {mode}", flush=True)
        master = output / f"{mode}.mkv"
        restore(source, master, mode)
        proxy(master, output / f"{mode}.webm")
        cook(master, output / f"{mode}.pk4")
        variants.append(
            {
                "id": mode,
                "video": f"movies/{mode}.webm",
                "master": f"movies/{mode}.mkv",
                "pack": f"movies/{mode}.pk4",
                "description": DESCRIPTIONS[mode],
                "workflow": MODELS["anime"] if mode == "anime" else FILTERS[mode],
            }
        )
    data = {
        "peaks": timeline(source, output),
        "fps": FPS,
        "frames": FRAMES,
        "variants": variants,
        "cues": CUES,
        "audio": "movies/opening.flac",
        "tiers": TIERS,
    }
    (output / "opening.vtt").write_text(subtitles(CUES))
    (output / "index.json").write_text(json.dumps(data, indent=2))


def verify_tier(folder, native, height):
    """Require a mounted stream, the original transition and visible replacement frames."""
    from ..scenes import compare

    log = (folder / "log.txt").read_text()
    stream = "opening.mpg" if height == 1080 else f"opening-{height}.mpg"
    if (
        f"Mounted media/movies/{stream} " not in log
        or "original XA timing" not in log
        or "Opening repeated 0 fields" not in log
    ):
        raise ValueError(f"Opening did not play at {height}p")
    baseline = json.loads((native / "report.json").read_text())
    actual = json.loads((folder / "report.json").read_text())
    if (
        actual["reason"] != "frames reached"
        or actual["vblanks"] != 640
        or actual["images"] != baseline["images"]
        or actual["counts"] != baseline["counts"]
        or actual["audio"]["underruns"]
    ):
        raise ValueError(f"Opening timing changed at {height}p")
    for tick in (50, 140, 260, 440):
        file = f"shot-{tick}.png"
        _, peak, blank = compare(native / file, folder / file)
        if not peak or blank:
            raise ValueError(f"No visible replacement at {height}p VBlank {tick}")


def verify(output, binary, disc=None):
    disc = resolve_disc(disc, allow_tree=False)
    if not disc.is_file():
        raise ValueError(f"Disc image not found: {disc}")
    packs = sorted(output.glob("*.pk4"))
    if not packs:
        raise ValueError("No opening packs")
    with tempfile.TemporaryDirectory() as work:
        native = Path(work) / "native"
        for pack in [None, *packs]:
            for height in TIERS if pack else (0,):
                folder = Path(work) / f"{pack.stem}-{height}" if pack else native
                flags = (
                    ["--pack", pack.resolve(), "--opening-tier", str(height)]
                    if pack
                    else []
                )
                cmd = [
                    binary,
                    "--headless",
                    "--set",
                    "qol.skip_logo=false",
                    "--internal-res",
                    "4",
                    "--set",
                    "video.aspect=display",
                    "--shot-present",
                    "1280x960",
                    *flags,
                    "--shot",
                    "50,140,260,440",
                    "--frames",
                    "640",
                    "--out",
                    folder,
                    disc,
                ]
                env = dict(
                    os.environ,
                    XDG_CONFIG_HOME=work,
                    BOF3_SAVE_DIR=str(folder / "saves"),
                    SDL_VIDEO_DRIVER="offscreen",
                    SDL_AUDIO_DRIVER="dummy",
                )
                subprocess.run(cmd, check=True, env=env, timeout=120)
                if pack:
                    verify_tier(folder, native, height)
                    print(pack.name, height, "verified", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "output", type=Path, help="Private output folder, fresh for new builds"
    )
    parser.add_argument("--root", type=Path, default=studio_root())
    parser.add_argument(
        "--disc",
        type=Path,
        help="USA disc cue for --verify",
    )
    source = parser.add_mutually_exclusive_group()
    source.add_argument("--anime", action="store_true")
    source.add_argument(
        "--edit",
        type=Path,
        help="Repack an edited 4:3 video, retaining the original game clock",
    )
    source.add_argument(
        "--verify",
        type=Path,
        metavar="BINARY",
        help="Replay every tier in an existing output folder with Enhanced",
    )
    args = parser.parse_args()
    if args.verify:
        try:
            verify(args.output, args.verify, args.disc)
        except ValueError as error:
            parser.error(str(error))
    elif args.edit:
        args.output.mkdir(parents=True)
        cook(args.edit, args.output / "opening.pk4")
    else:
        build(args.root, args.output, anime=args.anime)


if __name__ == "__main__":
    main()
