"""Audition conservative EQ against level-matched original excerpts, offline."""

import argparse
import json
import re
import subprocess
import wave
from pathlib import Path

import numpy as np

from .app import publish_site
from .project import indexes
from .sources import load_prepared

CURVES = {
    "original": "anull",
    "presence": "equalizer=f=2800:t=q:w=0.9:g=1.5",
    "warmth": "equalizer=f=180:t=q:w=0.9:g=1.5",
}


def rms(samples):
    return float(np.sqrt(np.mean(samples.astype(float) ** 2)))


def filter_pcm(data, rate, channels, curve):
    fmt = ["-f", "f32le", "-ar", str(rate), "-ac", str(channels)]
    result = subprocess.run(
        ["ffmpeg", "-v", "error", *fmt, "-i", "pipe:0", "-af", curve, *fmt, "pipe:1"],
        input=data.astype("<f4").tobytes(),
        capture_output=True,
        check=True,
    )
    return np.frombuffer(result.stdout, dtype="<f4")


def audition(row, folder):
    with wave.open(row["path"]) as source:
        if source.getsampwidth() != 2:
            raise ValueError(row["path"])
        rate = source.getframerate()
        channels = source.getnchannels()
        samples = (
            np.frombuffer(source.readframes(rate * 12), dtype="<i2").astype(float)
            / 32768
        )
    if rms(samples) < 0.0001:
        return None
    tracks = {}
    for name, curve in CURVES.items():
        filtered = (
            samples
            if name == "original"
            else filter_pcm(samples, rate, channels, curve)
        )
        if filtered.size != samples.size:
            raise ValueError("Unexpected frame count")
        tracks[name] = filtered * rms(samples) / rms(filtered)
    gain = min(1, 0.95 / max(np.abs(v).max() for v in tracks.values()))
    metrics = {}
    folder.mkdir(exist_ok=True)
    for name, data in tracks.items():
        pcm = np.rint(data * gain * 32768).astype("<i2")
        file = folder / f"{name}.wav"
        with wave.open(str(file), "wb") as target:
            target.setparams((channels, 2, rate, 0, "NONE", "not compressed"))
            target.writeframes(pcm.tobytes())
        metrics[name] = {
            "rms_dbfs": round(float(20 * np.log10(rms(pcm) / 32768)), 4),
            "peak": int(np.abs(pcm).max()),
            "filter": CURVES[name],
        }
    return {
        "id": row["id"],
        "source": row["source"],
        "rate": rate,
        "channels": channels,
        "frames": samples.size // channels,
        "gain": float(gain),
        "tracks": metrics,
    }


GROUPS = {"music": "Music", "movie": "Movie", "cdda": "CD audio"}
WAV = re.compile(
    r"(?:(?:xa-cues/(?:BMAG_XA|SCE_XA)|music/BGM|movie|cdda)/[a-z0-9_-]+"
    r"|banks/[a-z0-9_]+/samples/vag[0-9]{3})\.wav"
)


def markers(prepared, *, optional=False):
    """Native frame ranges, with an exclusive end. Preview-only copies may omit sidecars."""
    loops = {}
    for bank in prepared.get("banks", []):
        if optional and not Path(bank.get("sidecar") or "").is_file():
            continue
        for slot in json.loads(Path(bank["sidecar"]).read_text())["samples"]:
            if slot["loop_start"] is not None and slot["loop_end"] is not None:
                key = f"{bank['id']}#{slot['index']}"
                loops[key] = (slot["loop_start"], slot["loop_end"])
    for row in prepared["audio"]:
        if row["group"] != "music":
            continue
        if optional and not Path(row.get("sidecar") or "").is_file():
            continue
        tags = json.loads(Path(row["sidecar"]).read_text()).get("loop_samples")
        if tags:
            start = tags["LOOPSTART"]
            loops[row["id"]] = (start, start + tags["LOOPLENGTH"])
    return loops


def public_tracks(prepared, audio, report):
    """Export only public recording metadata, never preparation paths or sidecars."""
    names = {}
    catalog = audio / "catalog.json"
    if catalog.exists():
        cues = json.loads(catalog.read_text())
        for cue in cues["music"] + cues["xa_cues"]:
            names["audio:" + cue["id"]] = cue["title"] or cue["name"]
    matched = {
        row["id"]: key
        for key, row in report.items()
        if key in {"movie", "music", "magic00", "s_xa00", "voice"}
    }

    def track(key, path, title, group):
        wav = path.relative_to(audio).as_posix()
        if not WAV.fullmatch(wav) or path.resolve(strict=True) != path:
            raise ValueError(f"Unexpected audio file {wav}")
        if (
            not re.fullmatch(r"[a-zA-Z0-9:#@_-]+", key)
            or "/" in title.replace(" / ", "")
            or "\\" in title
        ):
            raise ValueError(f"Invalid track metadata for {wav}")
        with wave.open(str(path)) as clip:
            return {
                "id": key,
                "wav": wav,
                "title": title,
                "group": group,
                "rate": clip.getframerate(),
                "channels": clip.getnchannels(),
                "frames": clip.getnframes(),
                "match": matched.get(key),
            }

    for row in prepared["audio"]:
        key, path = row["id"], Path(row["path"])
        group = GROUPS.get(row["group"])
        if not group:
            group = "Scene cues" if "S_XA00" in row["source"] else "Voices"
        yield track(key, path, names.get(key) or path.stem.replace("_", " "), group)

    for bank in prepared.get("banks", []):
        folder = Path(bank["path"]).parent / "samples"
        # Empty VAB slots mean the last slot can exceed the sample count.
        for path in sorted(folder.glob("vag[0-9][0-9][0-9].wav")):
            slot = path.stem[3:]
            title = f"{Path(bank['source']).stem} · Sample {slot}"
            yield track(f"{bank['id']}#{int(slot)}", path, title, "Bank samples")


def web(root, prepared, report):
    dest = root / "audio"
    tracks = list(public_tracks(prepared, root / "work/t2-prepared/audio", report))
    loops = markers(prepared, optional=True)
    for track in tracks:
        if loop := loops.get(track["id"]):
            if not 0 <= loop[0] < loop[1] <= track["frames"]:
                raise ValueError(f"Invalid source loop for {track['id']}")
            track["loop"] = list(loop)
    masters = dest / "masters"
    index = masters / "index.json"
    if index.exists():
        entries = json.loads(index.read_text())["tracks"]
        for track in tracks:
            row = entries.get(track["id"])
            if not row:
                continue
            key = Path(row["engine"]).stem
            if not re.fullmatch(r"[a-f0-9]{64}", key):
                raise ValueError("Invalid audio master ID")
            engine = masters / "engine" / f"{key}.wav"
            flac = masters / "master" / f"{key}.flac"
            if not engine.is_file() or not flac.is_file():
                raise ValueError(f"Incomplete audio master {key}")
            if row["loop"] != track.get("loop", row["loop"]) or any(
                row[k] != track[k] for k in ("rate", "channels", "frames")
            ):
                raise ValueError(f"Stale audio master {key}")
            track.update(
                master=key,
                loop=row["loop"],
                rms=row["rms"],
                sourceRms=row["source_rms"],
                masterPeak=row["master_peak"],
                difference=row["difference_rms"],
            )
    indexes.write(dest / "tracks.json", tracks)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument(
        "--index-only",
        action="store_true",
        help="Update the Studio audio index without processing WAVs",
    )
    mode.add_argument(
        "--web-only",
        action="store_true",
        help="Refresh browser and catalog without processing WAVs",
    )
    args = parser.parse_args()
    root = args.root.resolve()
    dest = root / "audio"
    dest.mkdir(exist_ok=True)
    prepared = load_prepared(root / "work/t2-prepared", "audio", "banks")
    if args.index_only or args.web_only:
        metrics = dest / "metrics.json"
        web(root, prepared, json.loads(metrics.read_text()) if metrics.exists() else {})
        if args.web_only:
            publish_site(root)
        return
    groups = {}
    for row in prepared["audio"]:
        key = Path(row["source"]).stem.lower() if row["group"] == "xa" else row["group"]
        groups.setdefault(key, []).append(row)
    report = {}
    for key, rows in groups.items():
        for row in sorted(
            rows, key=lambda r: Path(r["path"]).stat().st_size, reverse=True
        ):
            result = audition(row, dest / key)
            if result:
                report[key] = result
                break
    (dest / "metrics.json").write_text(json.dumps(report, indent=2))
    web(root, prepared, report)


if __name__ == "__main__":
    main()
