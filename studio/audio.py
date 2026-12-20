"""Audition conservative EQ against level-matched original excerpts, offline."""

import argparse
import html
import json
import subprocess
import wave
from pathlib import Path

import numpy as np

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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    root = parser.parse_args().root
    dest = root / "audio"
    dest.mkdir(exist_ok=True)
    prepared = json.loads((root / "work/t2-prepared/prepared.json").read_text())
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
    page = """<!doctype html><meta charset=utf-8><meta name=viewport content="width=device-width, initial-scale=1">
<title>Enhanced · Audio</title><style>body{background:#101618;color:#ecede4;font:16px/1.6 system-ui;margin:4vw}a{color:#9fe2cb}h1,h2{color:#edc987;font-family:Georgia}section{display:flex;gap:14px;flex-wrap:wrap}audio{display:block;max-width:100%}p{max-width:80ch}</style>
<a href="../index.html">Enhanced studio</a><h1>Audio comparison</h1>
<p>Up to 12 seconds from each audible source family. Silent openings are skipped. The clips play at the original rate and channel count.
Presence adds 1.5 dB at 2.8 kHz. Warmth adds 1.5 dB at 180 Hz. Each variant matches the reference RMS with common headroom for peaks. Perceived loudness may still differ.
These WAV excerpts are for listening only. Source files remain unchanged.</p>
<a href="metrics.json">Track measurements</a>"""
    for key, row in report.items():
        page += f"<h2>{html.escape(row['id'])}</h2>{row['rate']} Hz · {row['frames']} frames<section>"
        for name, track in row["tracks"].items():
            page += f'<div>{name.title()} · {track["rms_dbfs"]:.2f} dBFS RMS<audio controls preload="none" src="{key}/{name}.wav"></audio></div>'
        page += "</section>"
    page += '<script>document.addEventListener("play",event=>{for(const t of document.querySelectorAll("audio"))if(t!==event.target)t.pause()},true)</script>'
    (dest / "index.html").write_text(page)


if __name__ == "__main__":
    main()
