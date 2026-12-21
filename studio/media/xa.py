"""Build optional Enhanced --pack replacements for the USA disc's XA streams.

The editable inputs are the native-rate engine WAVs in the mastering index.
Each signed LE16 sector keeps its original STR offset and payload fingerprint.
The untouched source sectors still control playback, CD timing and mixing.
"""

import argparse
import hashlib
import json
import re
import tempfile
import wave
from dataclasses import dataclass
from pathlib import Path

from pack_writer import write_pack

SECTOR = 2336
SAMPLES = 4032
MARKER = "media/xa/pcm16-v1"
STREAMS = {
    "LOGO/CAPCOM30.STR": "movie",
    "BIN/BMAG_XA/MAGIC00.STR": "magic",
    "BIN/SCE_XA/S_XA00.STR": "scenes",
    "BIN/SCE_XA/VOICE.STR": "voice",
}
# Each cue stays intact, including the two four-minute scene recordings.
TARGET_BYTES = 16 * 1024 * 1024


@dataclass(frozen=True)
class Cue:
    id: str
    channel: int
    sectors: range


def fingerprint(raw):
    """Match core::Fnv1a64 over the Mode 2 subheader, sound groups and trailer."""
    value = 14695981039346656037
    for byte in raw:
        value = ((value ^ byte) * 1099511628211) & 0xFFFFFFFFFFFFFFFF
    return value


def windows(prepared):
    cues = {key: [] for key in STREAMS}
    for path in sorted((prepared / "audio/xa-cues").glob("*/*.cue.json")):
        row = json.loads(path.read_text())
        stream = row["path"]
        first, last = row["first_sector"], row["last_sector"]
        step = 8 if stream == "BIN/SCE_XA/S_XA00.STR" else 16
        sectors = range(first, last + 1, step)
        if not sectors or sectors[-1] != last or len(sectors) != row["sector_count"]:
            raise ValueError(f"Invalid XA cue window in {path.name}")
        channel = row["channel"]
        if row["id"] != f"xa:{Path(stream).stem}#ch{channel}@{first}":
            raise ValueError(f"Incorrect XA cue identity in {path.name}")
        cues[stream].append(Cue("audio:" + row["id"], channel, sectors))
    return cues


def movie_cue(raw):
    # The logo's audio is channel 1. Its trailing channel 0 padding is silent.
    offsets = [
        i
        for i in range(len(raw) // SECTOR)
        if raw[i * SECTOR + 1] == 1 and raw[i * SECTOR + 2] & 4
    ]
    if not offsets or offsets != list(range(offsets[0], offsets[-1] + 1, 8)):
        raise ValueError("Invalid logo XA interleave")
    return Cue("audio:movie:capcom30", 1, range(offsets[0], offsets[-1] + 1, 8))


def packets(stream, raw, cue, wav):
    """Reject missing samples, swapped channels and unsupported coding."""
    with wave.open(str(wav), "rb") as source:
        channels = source.getnchannels()
        if (
            channels not in (1, 2)
            or source.getsampwidth() != 2
            or source.getframerate() != 37800
            or source.getnframes() * channels != len(cue.sectors) * SAMPLES
        ):
            raise ValueError(f"Expected exact native 37800 Hz PCM16 for {cue.id}")
        for offset in cue.sectors:
            sector = raw[offset * SECTOR : (offset + 1) * SECTOR]
            if (
                offset < 0
                or len(sector) != SECTOR
                or sector[:4] != sector[4:8]
                or sector[:2] != bytes([1, cue.channel])
                or not sector[2] & 4
                or sector[3] != channels - 1
            ):
                raise ValueError(f"Unexpected XA sector at {stream}:{offset}")
            pcm = source.readframes(SAMPLES // channels)
            if len(pcm) != SAMPLES * 2:
                raise ValueError(f"Truncated PCM for {cue.id}")
            name = f"media/xa/{stream.lower()}/{offset:08x}-{fingerprint(sector):016x}.s16le"
            yield name, pcm


def build(work, mastered, output, groups):
    groups = set(groups)
    if not groups or groups - set(STREAMS.values()):
        raise ValueError("Choose one or more XA stream groups")
    tracks = json.loads((mastered / "index.json").read_text())["tracks"]
    cues = windows(work / "t2-prepared")
    output.mkdir(parents=True, exist_ok=True)
    packs = []
    with tempfile.TemporaryDirectory(dir=output) as temp:
        stage = Path(temp)
        for stream, group in STREAMS.items():
            if group not in groups:
                continue
            raw = (work / "t1-extracted/disc" / stream).read_bytes()
            if len(raw) % SECTOR:
                raise ValueError(f"Truncated XA container {stream}")
            if group == "movie":
                cues[stream] = [movie_cue(raw)]
            else:
                prefix = f"audio:xa:{Path(stream).stem}#"
                expected = {key for key in tracks if key.startswith(prefix)}
                if not expected or expected != {cue.id for cue in cues[stream]}:
                    raise ValueError(
                        f"Prepared and mastered XA cues differ for {stream}"
                    )
            covered = set()
            entries = {}
            ids = []
            number = 1
            for cue in sorted(cues[stream], key=lambda c: c.sectors.start):
                if not covered.isdisjoint(cue.sectors):
                    raise ValueError(f"Overlapping XA sectors for {cue.id}")
                covered.update(cue.sectors)
                name = tracks[cue.id]["engine"]
                if not re.fullmatch(r"engine/[0-9a-f]{64}\.wav", name):
                    raise ValueError(f"Unexpected engine path for {cue.id}")
                if (
                    entries
                    and (len(entries) + len(cue.sectors)) * SAMPLES * 2 > TARGET_BYTES
                ):
                    packs.append(save_pack(stage, group, number, ids, entries))
                    entries, ids = {}, []
                    number += 1
                entries.update(packets(stream, raw, cue, mastered / name))
                ids.append(cue.id)
            packs.append(save_pack(stage, group, number, ids, entries))
        # A partial recook must keep the other installed streams selectable.
        order = list(STREAMS.values())
        if groups != set(order) and (output / "index.json").exists():
            from .launch_media import index, xa_packs

            other = [
                row for row in index(output)["packs"] if row["group"] not in groups
            ]
            if other:
                list(xa_packs(output, {row["group"] for row in other}))
                packs.extend(other)
                packs.sort(key=lambda row: (order.index(row["group"]), row["file"]))
        data = {"version": 1, "packs": packs}
        (stage / "index.json").write_text(json.dumps(data, indent=2) + "\n")
        for pack in packs:
            if pack["group"] in groups:
                (stage / pack["file"]).replace(output / pack["file"])
        (stage / "index.json").replace(output / "index.json")
    return data


def save_pack(stage, group, number, ids, entries):
    path = stage / f"xa-{group}-{number:02}.pk4"
    write_pack(path, {MARKER: b"1\n", **entries})
    return {
        "file": path.name,
        "group": group,
        "tracks": ids,
        "sectors": len(entries),
        "bytes": path.stat().st_size,
        "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--work", type=Path, required=True, help="Contains t1-extracted and t2-prepared"
    )
    parser.add_argument(
        "--mastered", type=Path, default=Path("build/validation/mastered")
    )
    parser.add_argument("--out", type=Path, default=Path("build/validation/xa/packs"))
    parser.add_argument(
        "--groups",
        nargs="+",
        choices=list(STREAMS.values()),
        default=list(STREAMS.values()),
    )
    args = parser.parse_args()
    packs = build(args.work, args.mastered, args.out, args.groups)["packs"]
    print(
        f"{len(packs)} packs, {sum(len(p['tracks']) for p in packs)} cues, {sum(p['sectors'] for p in packs)} sectors"
    )


if __name__ == "__main__":
    main()
