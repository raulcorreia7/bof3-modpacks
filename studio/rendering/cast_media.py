"""Generate compact H.264 playback copies while retaining lossless RGB cast masters."""

import argparse
import hashlib
import json
import math
import subprocess
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from .clips import fingerprint

# The response banner appears before the next overlay loads. These leads are
# measured in VBlanks on the Dauna and Yraall routes, at stride two.
BANNER_LEAD = {"emi/bmagic/magic120/03": 18, "emi/bmagic/magic069/03": 12}

# Keep the full 4× image. Bound short bursts from additive effects so that
# both sides fit one network connection, including at double speed.
VIDEO = (
    "-vf",
    (
        "scale=out_color_matrix=bt709:out_range=pc:flags=area+accurate_rnd+full_chroma_int+full_chroma_inp,"
        "format=yuv420p,setparams=range=full:color_primaries=bt709:color_trc=bt709:colorspace=bt709"
    ),
    "-c:v",
    "libx264",
    "-threads",
    "2",
    "-x264-params",
    "lookahead-threads=1",
    "-preset",
    "fast",
    "-tune",
    "fastdecode",
    "-crf",
    "19",
    "-maxrate",
    "4300k",
    "-bufsize",
    "3600k",
    "-g",
    "60",
    "-color_range",
    "pc",
    "-colorspace",
    "bt709",
    "-color_primaries",
    "bt709",
    "-color_trc",
    "bt709",
)


def effect_frames(proof):
    """Exclude the first frame from the next battle action and everything after it."""
    count = proof["frames"]
    start, stride = proof["firstTick"], proof["stride"]
    if count <= 0 or stride <= 0:
        raise ValueError("Invalid cast sampling rate")
    for event in proof["events"]:
        tick = event["vblank"]
        if event["image"].startswith("emi/bmagic/") and tick > proof["loaded"]:
            end = tick - BANNER_LEAD.get(event["image"], 0)
            count = min(count, (end - start + stride - 1) // stride)
    poster, remainder = divmod(proof["tick"] - start, stride)
    if remainder or not 0 <= poster < count:
        raise ValueError("Cast key frame outside the selected action")
    return count


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def preview_record(master, proof):
    """A proxy is valid only for the same recording and playable frame range."""
    target = master.with_suffix(".mp4")
    try:
        index = json.loads(master.with_suffix(".mp4.json").read_text())
        if (
            index["source"] == proof["sha256"]
            and index["fps"] == proof["fps"]
            and index["frames"] == effect_frames(proof)
            and index["sha256"] == digest(target)
        ):
            return index
    except (
        FileNotFoundError,
        KeyError,
        TypeError,
        UnicodeDecodeError,
        json.JSONDecodeError,
    ):
        return None
    return None


def make_preview(master):
    proof = json.loads(master.with_suffix(".json").read_text())
    # Grouped recordings made before direct replays can lack a checksum.
    if "proof" in proof or "checksum" in proof:
        body = {key: value for key, value in proof.items() if key != "checksum"}
        if proof.get("checksum") != fingerprint(body):
            raise ValueError(f"Damaged cast metadata {master.name}")
    fps = proof["fps"]
    if not math.isfinite(fps) or fps <= 0:
        raise ValueError(f"Invalid frame rate for {master.name}")
    frames = effect_frames(proof)
    if digest(master) != proof["sha256"]:
        raise ValueError(f"Unverified RGB master {master.name}")
    preview = preview_record(master, proof)
    if preview and preview.get("recipe") == fingerprint(VIDEO):
        return False
    with tempfile.TemporaryDirectory(dir=master.parent) as tmp:
        target = Path(tmp) / "preview.mp4"
        subprocess.run(
            [
                "ffmpeg",
                "-v",
                "error",
                "-threads",
                "2",
                "-i",
                master,
                "-t",
                f"{frames / proof['fps']:.9f}",
                *VIDEO,
                "-c:a",
                "aac",
                "-b:a",
                "160k",
                "-movflags",
                "+faststart",
                target,
            ],
            check=True,
            timeout=180,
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
                    target,
                ],
                timeout=20,
            )
        )["streams"]
        if (
            [s["codec_name"] for s in streams] != ["h264", "aac"]
            or streams[0].get("color_range") != "pc"
            or any(
                streams[0].get(field) != "bt709"
                for field in ("color_space", "color_transfer", "color_primaries")
            )
            or int(streams[0]["nb_read_packets"]) != frames
            or int(streams[1]["channels"]) != 2
            or abs(float(streams[1]["duration"]) - frames / proof["fps"]) > 0.04
        ):
            raise ValueError(f"Playback copy failed timing checks for {master}")
        metadata = target.with_suffix(".json")
        metadata.write_text(
            json.dumps(
                {
                    "sha256": digest(target),
                    "source": proof["sha256"],
                    "frames": frames,
                    "fps": fps,
                    "recipe": fingerprint(VIDEO),
                }
            )
        )
        target.replace(master.with_suffix(".mp4"))
        metadata.replace(master.with_suffix(".mp4.json"))
    return True


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--validation", type=Path, default=Path("build/validation"))
    parser.add_argument("--ids", nargs="+", type=int)
    parser.add_argument("--jobs", type=int, default=2, choices=range(1, 7))
    args = parser.parse_args()
    clips = args.validation / "clips"
    masters = sorted(
        p
        for parent in (clips, clips / "revamp")
        for p in parent.glob("[0-9][0-9][0-9].webm")
        if not args.ids or int(p.stem) in args.ids
    )
    if not masters or (args.ids and set(args.ids) - {int(p.stem) for p in masters}):
        parser.error("Choose recorded cast IDs")
    with ThreadPoolExecutor(args.jobs) as workers:
        cooked = sum(workers.map(make_preview, masters))
    print(f"Verified {len(masters)} playback copies, encoded {cooked}")


if __name__ == "__main__":
    main()
