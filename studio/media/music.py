"""Trace retail EMI → SEP → MIDI and the corresponding VAB → SoundFont.

Build into a fresh music/ folder, rehearse a cue with --render CUE, or create
a tempo-only asset pack with --score CUE. Cook sample WAVs via studio.media.banks.
The extracted .seq contains a four-slot Sony SEP.
"""

import argparse
import hashlib
import io
import json
import re
import struct
import subprocess
import tempfile
import wave
from pathlib import Path

from pack_writer import write_pack

from ..project import indexes
from . import banks


def expand(data):
    """Expand running status without rewriting any delta times or controller events."""
    result = bytearray()
    at = status = 0

    def vlq():
        nonlocal at
        value = 0
        for _ in range(4):
            if at >= len(data):
                break
            c = data[at]
            at += 1
            result.append(c)
            value = (value << 7) + (c & 127)
            if c < 128:
                return value
        raise ValueError("Invalid variable length quantity")

    while at < len(data):
        vlq()
        if at == len(data):
            raise ValueError("Missing sequence event")
        if data[at] >= 128:
            status = data[at]
            at += 1
        result.append(status)
        if status == 255 and at < len(data):
            result.append(data[at])
            at += 1
            size = vlq()
        elif 128 <= status < 240:
            size = 1 if status >> 4 in (12, 13) else 2
        else:
            raise ValueError("Unsupported sequence event")
        if at + size > len(data):
            raise ValueError("Truncated sequence event")
        result.extend(data[at : at + size])
        at += size
    return bytes(result)


def sequences(package):
    """Check all four Sony SEP slots, including silent placeholders."""
    if package[:6] != b"pQES\0\0":
        raise ValueError("Invalid SEP header")
    pos = 6
    rows = []
    for slot in range(4):
        if pos + 13 > len(package):
            raise ValueError("Missing SEP slot")
        number, ticks, tempo, top, bottom, size = struct.unpack_from(
            ">HH3sBBI", package, pos
        )
        pos += 13
        if number != slot or pos + size > len(package):
            raise ValueError("Invalid SEP range")
        body = package[pos : pos + size]
        track = (
            b"\x00\xff\x51\x03"
            + (tempo if any(tempo) else b"\x07\xa1\x20")
            + b"\x00\xff\x58\x04"
            + bytes([top or 4, bottom or 2, 24, 8])
            + expand(body)
            + b"\x00\xff\x2f\x00"
        )
        midi = (
            struct.pack(">4sIHHH4sI", b"MThd", 6, 0, 1, ticks, b"MTrk", len(track))
            + track
        )
        rows.append((pos, size, midi))
        pos += size
    if pos != len(package):
        raise ValueError("Unexpected SEP trailing bytes")
    return rows


def resolve(root, source, options):
    if not banks.SOURCE.fullmatch(source):
        raise ValueError("Invalid EMI path")
    base = root / "work/t1-extracted"
    disc = (base / "disc" / source).read_bytes()
    if disc[8:16] != b"MATH_TBL" or not 0 < int.from_bytes(disc[:4], "little") < 128:
        raise ValueError("Invalid EMI table")
    pos = banks.SECTOR
    entries = []
    for i in range(int.from_bytes(disc[:4], "little")):
        size, arg, kind = struct.unpack_from("<II4xH", disc, (i + 1) * 16)
        entries.append((kind, arg, pos, size))
        pos += ((size + banks.SECTOR - 1) // banks.SECTOR) * banks.SECTOR
    [(entry, selector, start, size)] = [
        (i, arg, p, n) for i, (kind, arg, p, n) in enumerate(entries) if kind == 10
    ]
    folder = base / "catalog/audio-sequence" / Path(source).with_suffix("")
    sep = (folder / f"{entry}.seq").read_bytes()
    if sep != disc[start : start + size] or len(sep) != size:
        raise ValueError(f"{source}: extracted SEP differs from disc")
    [vh] = [
        i
        for i, (kind, arg, _, _) in enumerate(entries)
        if kind == 6 and arg == selector
    ]
    [slug] = [
        name for name in options if len(options) == 1 or name.endswith(f"_slot{vh}")
    ]
    bank = banks.load_bank(root, slug)
    if bank.archive != source or entries[bank.entry][1] != selector:
        raise ValueError(f"{source}: inconsistent VAB")
    info = {
        "bank": slug,
        "header": vh,
        "body": bank.entry,
        "selector": selector,
        "entry": entry,
        "sha256": hashlib.sha256(sep).hexdigest(),
        "samples": len(bank.samples),
    }
    return info, folder, sequences(sep)


def catalog(root):
    prepared = root / "work/t2-prepared"
    audio = prepared / "audio"
    songs = json.loads((audio / "catalog.json").read_bytes())["music"]
    tracks = {
        r["id"]: r
        for r in json.loads((audio / "music/index.json").read_bytes())["tracks"]
    }
    options = {}
    for bank in json.loads((prepared / "prepared.json").read_bytes())["banks"]:
        options.setdefault(bank["source"], []).append(
            bank["id"].removeprefix("audio:bank:")
        )
    archives = {}
    rows = []
    for song in songs:
        source = song["path"]
        if source not in archives:
            archives[source] = resolve(root, source, options[source])
        info, folder, slots = archives[source]
        i = song["index"]
        key = f"music:{Path(source).stem}#{i}"
        if key != song["id"] or not 0 <= i < len(slots):
            raise ValueError("Mismatched cue ID")
        offset, length, expected = slots[i]
        ref = tracks["audio:music:" + (song["same_as"] or key.split(":")[1])]
        mid = ref["midi"]
        if not re.fullmatch(r"audio/music/BGM/[a-z0-9_-]+\.mid", mid):
            raise ValueError("Invalid MIDI path")
        if (
            expected != (folder / f"music-{Path(source).stem}-{i}.mid").read_bytes()
            or expected != (prepared / mid).read_bytes()
        ):
            raise ValueError(f"{key}: native MIDI events differ from the reference")
        sf2 = f"audio/banks/{info['bank']}/bank.sf2"
        if not (prepared / sf2).is_file() or not (prepared / ref["wav"]).is_file():
            raise FileNotFoundError(f"{key}: missing reference or bank")
        rows.append(
            dict(
                id="audio:" + key,
                title=song["title"] or song["name"],
                source=source,
                slot=i,
                offset=offset,
                length=length,
                ref=ref["id"],
                detail=song["detail"],
                midi=mid,
                sf2=sf2,
                wav=ref["wav"],
                **info,
            )
        )
    if len({r["id"] for r in rows}) != len(rows):
        raise ValueError("Duplicate music cue")
    return sorted(rows, key=lambda r: (r["id"] != r["ref"], r["id"]))


def build(root, output, *, index_only=False):
    if output.is_symlink() or (
        index_only and output.absolute() != (root / "music").absolute()
    ):
        raise ValueError("Refresh only the project music folder")
    output.mkdir(parents=True, exist_ok=True)
    if not index_only and any(output.iterdir()):
        raise FileExistsError("Use an empty music output directory")
    rows = catalog(root)
    target = output / "tracks.json"
    if index_only and target.exists():
        if indexes.read(target, "const musicCues=") != rows:
            raise FileExistsError(f"Preserving changed music index {target}")
        return rows
    indexes.write(target, rows)
    return rows


def render(midi, sf2, output):
    """Render a listening copy offline using FluidSynth, retaining any existing files."""
    if output.suffix.lower() != ".wav" or output.exists():
        raise ValueError("Choose a new .wav file")
    with tempfile.TemporaryDirectory() as tmp:
        result = Path(tmp) / "listen.wav"
        subprocess.run(
            [
                "fluidsynth",
                "-ni",
                "-F",
                str(result),
                "-r",
                "44100",
                "-T",
                "wav",
                "-O",
                "s16",
                str(sf2.resolve(strict=True)),
                str(midi.resolve(strict=True)),
            ],
            check=True,
            timeout=180,
        )
        with wave.open(str(result)) as wav:
            if not wav.getnframes() or not any(wav.readframes(wav.getnframes())):
                raise ValueError("Empty FluidSynth render")
        with output.open("xb") as file:
            file.write(result.read_bytes())


def midi_tempo(source, edited):
    """Match the exact expanded SMF with either one or both end markers."""
    if len(edited) < 29 or source[22:26] != b"\0\xffQ\x03":
        raise ValueError("Missing initial tempo")
    expected = bytearray(source)
    if len(edited) == len(source) - 4 and source.endswith(b"\xff/\x00\x00\xff/\x00"):
        del expected[-4:]
        struct.pack_into(">I", expected, 18, len(expected) - 22)
    expected[26:29] = edited[26:29]
    if edited != expected:
        raise ValueError(
            "Only initial tempo can change. Restore all events, programs and timing."
        )
    return int.from_bytes(edited[26:29], "big")


def tempo_package(package, slot, usec):
    """Keep every event and slot boundary identical to the native package."""
    if not 250000 <= usec <= 1500000:
        raise ValueError("Expected 40–240 BPM")
    start = sequences(package)[slot][0] - 9
    result = package[:start] + usec.to_bytes(3, "big") + package[start + 3 :]
    if result == package:
        raise ValueError("Tempo unchanged. No pack needed.")
    return result


def pack(root, row, output, *, bpm=None, midi=None):
    if (bpm is None) == (midi is None):
        raise ValueError("Specify either --bpm or --midi")
    if output.suffix.lower() not in (".zip", ".pk4") or output.exists():
        raise ValueError("Choose a new .zip (or legacy .pk4) file")
    source = row["source"]
    entry = row["entry"]
    folder = (
        root / "work/t1-extracted/catalog/audio-sequence" / Path(source).with_suffix("")
    )
    sep = (folder / f"{entry}.seq").read_bytes()
    if banks.digest(sep) != row["sha256"]:
        raise ValueError("Original SEP changed after indexing")
    if midi is not None:
        if midi.stat().st_size > banks.MAX_PAYLOAD * 2:
            raise ValueError("Oversized MIDI")
        usec = midi_tempo(sequences(sep)[row["slot"]][2], midi.read_bytes())
    else:
        if not 40 <= bpm <= 240:
            raise ValueError("Expected 40–240 BPM")
        usec = round(60_000_000 / bpm)
    payload = tempo_package(sep, row["slot"], usec)
    path = f"assets/music/{Path(source).stem.lower()}.sep"
    manifest = f'[[entries]]\narchive = "{source}"\nentry = {entry}\nsha256 = "{row["sha256"]}"\nfile = "{path}"\n'
    archive = io.BytesIO()
    write_pack(archive, {path: payload, "assets/entries.toml": manifest.encode()})
    with output.open("xb") as file:
        file.write(archive.getbuffer())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("output", type=Path)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument(
        "--index-only",
        action="store_true",
        help="Add or verify the JSON cue list in the project music folder",
    )
    mode.add_argument(
        "--score",
        metavar="CUE",
        help="Cook a native initial tempo change to a fresh ZIP",
    )
    parser.add_argument("--bpm", type=int, help="40–240 beats per minute for --score")
    mode.add_argument(
        "--render",
        metavar="CUE",
        help="Render a cue such as 'audio:music:BGM000#0' instead of building the page",
    )
    parser.add_argument("--midi", type=Path)
    parser.add_argument("--sf2", type=Path)
    args = parser.parse_args()
    if args.bpm is not None and not args.score:
        parser.error("--bpm requires --score")
    if args.render or args.score:
        row = next(
            (r for r in catalog(args.root) if r["id"] == (args.score or args.render)),
            None,
        )
        if not row:
            parser.error("Unknown cue")
        if args.score:
            if args.sf2:
                parser.error("--sf2 is for rehearsal only")
            try:
                pack(args.root, row, args.output, bpm=args.bpm, midi=args.midi)
            except ValueError as exc:
                parser.error(str(exc))
            print(f"{row['id']} → {args.output}")
            return
        base = args.root / "work/t2-prepared"
        render(
            args.midi or base / row["midi"], args.sf2 or base / row["sf2"], args.output
        )
    elif args.midi or args.sf2:
        parser.error("--midi and --sf2 require --render")
    else:
        rows = build(args.root, args.output, index_only=args.index_only)
        print(
            f"{len(rows)} cues across {len({r['source'] for r in rows})} SEP packages"
        )


if __name__ == "__main__":
    main()
