"""Cook private US VAB edits for Enhanced --asset-pack without rebuilding instruments.

The editable inputs are the native-rate mono WAVs, never rendered songs, SoundFonts
or the 48 kHz listening masters. Each PK4 replaces only complete type-7 EMI bodies.
See https://psx.arthus.net/sdk/Psy-Q/DOCS/Devrefs/Filefrmt.pdf#page=213
and https://psx-spx.consoledev.net/soundprocessingunitspu/
for the VH size units and SPU block flags. Enhanced's ResolveEmiAsset and ReadAssets
define payload limits, archive pairing, and original-byte hashes.
"""

import argparse
import hashlib
import json
import math
import re
import struct
import subprocess
import tempfile
import wave
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
from functools import lru_cache
from io import BytesIO
from pathlib import Path

import numpy as np

from pack_writer import write_pack

from .. import paths

SECTOR = 2048
BLOCK = 16
FRAMES = 28
RATE = 44100
MAX_PAYLOAD = 512 * 1024
TOOL = paths.MODS_DIR / "build/tools/bof3"
BANK = re.compile(r"[a-z0-9_]+")
SOURCE = re.compile(r"BIN/[A-Z0-9_]+/[A-Z0-9_]+\.EMI")
SLOT = re.compile(r"audio:bank:([a-z0-9_]+)#([1-9][0-9]{0,2})")


def digest(data):
    return hashlib.sha256(data).hexdigest()


@dataclass(frozen=True)
class Sample:
    slot: int
    offset: int
    size: int
    frames: int
    loop: tuple[int, int] | None


@dataclass(frozen=True)
class Bank:
    name: str
    archive: str
    entry: int
    body: bytes
    samples: tuple[Sample, ...]


def layout(raw):
    """The first END is authoritative, even with trailing blocks or a dummy loop."""
    start = None
    for i, flag in enumerate(raw[1::BLOCK]):
        if flag & 4:
            start = i * FRAMES
        if flag & 1:
            stop = (i + 1) * FRAMES
            if flag & 2:
                if start is None:
                    raise ValueError("Missing VAG loop start")
                return stop, (start, stop)
            return stop, None
    raise ValueError("Missing VAG end block")


def read_entries(disc, entry, header_entry=None):
    """Resolve an unmodified EMI body and its unique, load-argument-matched header."""
    if not SECTOR <= len(disc) <= 8 * 1024**2 or disc[8:16] != b"MATH_TBL":
        raise ValueError("Expected an Enhanced-compatible EMI")
    count = struct.unpack_from("<I", disc)[0]
    if not 0 <= entry < count < SECTOR // 16:
        raise ValueError("Invalid EMI entry number")
    pos = SECTOR
    rows = []
    for i in range(1, count + 1):
        size, arg, kind = struct.unpack_from("<II4xH", disc, 16 * i)
        if pos + size > len(disc):
            raise ValueError("Truncated EMI")
        rows.append((kind, arg, pos, size))
        pos += ((size + SECTOR - 1) // SECTOR) * SECTOR
    kind, argument, start, size = rows[entry]
    if kind != 7 or not 0 < size <= MAX_PAYLOAD or size % BLOCK:
        raise ValueError("Invalid VAB body entry")
    headers = [
        (i, disc[p : p + n])
        for i, (t, arg, p, n) in enumerate(rows)
        if t == 6 and arg == argument and disc[p : p + 4] == b"pBAV"
    ]
    if len(headers) != 1:
        raise ValueError("Expected one matching VAB header")
    if header_entry is not None and headers[0][0] != header_entry:
        raise ValueError("Wrong VAB header slot")
    return headers[0][1], disc[start : start + size]


def sample_table(header, body):
    if len(header) < 32 or header[:4] != b"pBAV":
        raise ValueError("Expected VAB header")
    version, fullsize, programs, count = struct.unpack_from("<I4xI2xH2xH", header, 4)
    table = 32 + 128 * 16 + programs * 16 * 32
    if (
        version != 7
        or len(header) != table + 512
        or fullsize != len(header) + len(body)
        or not 0 < count < 256
    ):
        raise ValueError("Invalid VAB table dimensions")
    sizes = struct.unpack_from(f"<{count}H", header, table + 2)
    if sum(sizes) * 8 != len(body) or any(units % 2 for units in sizes):
        raise ValueError("Misaligned or inconsistent VAG sizes")
    samples = []
    pos = 0
    for slot, units in enumerate(sizes, 1):
        if not units:
            continue
        size = units * 8
        frames, loop = layout(body[pos : pos + size])
        samples.append(Sample(slot, pos, size, frames, loop))
        pos += size
    return tuple(samples)


def load_bank(root, name):
    if not BANK.fullmatch(name):
        raise ValueError("Invalid bank name")
    work = root / "work"
    sidecar = work / "t2-prepared/audio/banks" / name / "bank.vab.json"
    meta = json.loads(sidecar.read_bytes())
    source = meta["source"]
    if not SOURCE.fullmatch(source) or not re.fullmatch(r"[0-9]+\.vb", meta["body"]):
        raise ValueError(f"{name}: invalid bank source")
    if not re.fullmatch(r"[0-9]+\.vh", meta["header"]):
        raise ValueError("Invalid VAB header slot")
    slug = re.sub("[^a-z0-9]+", "_", source[4:-4].lower()).strip("_")
    header_entry = int(Path(meta["header"]).stem)
    if name not in (slug, f"{slug}_slot{header_entry}"):
        raise ValueError(f"{name}: mismatched bank source")
    entry = int(Path(meta["body"]).stem)
    header, body = read_entries(
        (work / "t1-extracted/disc" / source).read_bytes(), entry, header_entry
    )
    samples = sample_table(header, body)
    expected = [
        (
            s.slot,
            s.offset,
            s.size,
            f"samples/vag{s.slot:03}.wav",
            *(s.loop or (None, None)),
        )
        for s in samples
    ]
    actual = [
        (s["index"], s["offset"], s["size"], s["file"], s["loop_start"], s["loop_end"])
        for s in meta["samples"]
    ]
    if actual != expected:
        raise ValueError(
            f"{name}: prepared slots or loop markers do not match the disc"
        )
    return Bank(name, source, entry, body, samples)


def pcm(data, frames):
    try:
        with wave.open(BytesIO(data)) as wav:
            if (
                wav.getframerate(),
                wav.getnchannels(),
                wav.getsampwidth(),
                wav.getnframes(),
            ) != (RATE, 1, 2, frames):
                raise ValueError(f"Expected {frames} mono PCM16 frames at {RATE} Hz")
            audio = wav.readframes(frames)
    except (wave.Error, EOFError) as error:
        raise ValueError("Invalid WAV") from error
    if len(audio) != frames * 2:
        raise ValueError("Truncated WAV")
    return audio


def check_markers(data, loop):
    """An editor may strip smpl. If it writes a loop, require the disc's timing."""
    pos = 12
    while pos + 8 <= len(data):
        tag, size = struct.unpack_from("<4sI", data, pos)
        pos += 8
        if pos + size > len(data):
            raise ValueError("Truncated WAV chunk")
        if tag == b"smpl":
            if size < 36:
                raise ValueError("Truncated WAV sample markers")
            count = struct.unpack_from("<I", data, pos + 28)[0]
            if count:
                if count != 1 or size < 60:
                    raise ValueError("Expected a single WAV loop")
                kind, start, end = struct.unpack_from("<III", data, pos + 40)
                if kind != 0 or (start, end + 1) != loop:
                    raise ValueError("Edited loop does not match the disc")
        pos += size + (size & 1)


def codec(tool, mode, files, out):
    result = subprocess.run(
        [tool, "assets", mode, "vag", *files, "-o", out],
        capture_output=True,
        check=False,
    )
    if result.returncode:
        raise ValueError(
            f"VAG {mode} failed: {result.stderr.decode(errors='replace')[:400]}"
        )
    return out.read_bytes()


def decode(tool, folder, raw, loop):
    """Decode via the same SPU codec as preparation, including one loop re-entry.

    A temporary one-slot header isolates the selected blocks. The second pass
    continues predictor history, as real playback does. Neither it nor the
    synthetic header enters a pack.
    """
    frames, actual = layout(raw)
    if actual != loop:
        raise ValueError("Loop flags changed during encoding")
    body = bytearray(raw[: frames // FRAMES * BLOCK])
    if loop:
        repeat = body[loop[0] // FRAMES * BLOCK :]
        body[1 - BLOCK] &= ~1
        body.extend(repeat)
        frames += loop[1] - loop[0]
    if len(body) // 8 > 65535:
        raise ValueError("Sample and repeat exceed the VAB size field")
    header = bytearray(32 + 2048 + 512)
    struct.pack_into(
        "<4sIIIHHHHBB",
        header,
        0,
        b"pBAV",
        7,
        0,
        len(header) + len(body),
        0,
        0,
        0,
        1,
        127,
        64,
    )
    struct.pack_into("<H", header, 2082, len(body) // 8)
    vh, vb = folder / "sample.vh", folder / "sample.vb"
    vh.write_bytes(header)
    vb.write_bytes(body)
    wav = codec(tool, "export", [vh, vb, "--index", "1"], folder / "decoded.wav")
    return pcm(wav, frames)


def encode(tool, folder, original, target):
    # The leading reset block protects the start of the voice from prior history.
    if original[:BLOCK] == bytes(BLOCK):
        target = bytes(FRAMES * 2) + target[FRAMES * 2 :]
    file = folder / "target.wav"
    with wave.open(str(file), "wb") as wav:
        wav.setparams((1, 2, RATE, 0, "NONE", "not compressed"))
        wav.writeframes(target)
    raw = bytearray(codec(tool, "import", [file], folder / "candidate.vag"))
    if len(raw) != len(target) // (FRAMES * 2) * BLOCK:
        raise ValueError("Encoded VAG has an unexpected length")
    raw[1::BLOCK] = original[1 : len(raw) : BLOCK]
    raw.extend(original[len(raw) :])
    return bytes(raw)


def quality(source, target, candidate):
    """Prefer the disc if the requested change is lost in re-quantization."""
    before, goal, after = (
        np.frombuffer(data, "<i2").astype(np.float64)
        for data in (source, target, candidate)
    )
    error = float(np.sum((goal - after) ** 2))
    original_error = float(np.sum((goal - before) ** 2))
    signal = float(np.sum(goal**2))
    ratio = error / max(1, original_error)
    snr = 10 * math.log10(max(1, signal) / max(1, error)) if error else None
    clipped = int(np.count_nonzero((after >= 32767) | (after <= -32768)))
    reference = int(np.count_nonzero((goal >= 32767) | (goal <= -32768)))
    if ratio >= 0.9:
        status = "below-gain"
    elif snr is not None and snr < 24:
        status = "quantization"
    elif clipped > reference:
        status = "clipping"
    else:
        status = "changed"
    return {
        "status": status,
        "error_ratio": round(ratio, 6),
        "snr_db": None if snr is None else round(snr, 3),
        "clipped": clipped,
    }


def retain_segments(original, candidate, source, target, after):
    """Keep the closer encoding between independent SPU predictor resets.

    Switching streams mid-filter alters subsequent PCM. Only switch where both
    filters ignore history or both histories are identical. Loop re-entry has
    another history, so looped samples stay whole.
    """
    before, goal, decoded = (
        np.frombuffer(data, "<i2").astype(np.float64).reshape(-1, FRAMES)
        for data in (source, target, after)
    )
    count = len(goal)
    blocks = np.frombuffer(original, "u1").reshape(-1, BLOCK)
    result = np.frombuffer(candidate, "u1").reshape(-1, BLOCK).copy()
    cuts = (blocks[:count, 0] < 16) & (result[:count, 0] < 16)
    cuts[0] = True
    cuts[1:] |= np.all(before[:-1, -2:] == decoded[:-1, -2:], axis=1)
    starts = np.flatnonzero(cuts)
    if len(starts) < 2:
        return candidate
    gain = np.sum((before - goal) ** 2 - (decoded - goal) ** 2, axis=1)
    keep = np.add.reduceat(gain, starts) <= 0
    mask = np.repeat(keep, np.diff(np.append(starts, count)))
    result[:count][mask] = blocks[:count][mask]
    return result.tobytes()


def convert(tool, original, target):
    frames, loop = layout(original)
    if len(target) != frames * 2:
        raise ValueError("VAG frame count mismatch")
    with tempfile.TemporaryDirectory() as work:
        folder = Path(work)
        source = decode(tool, folder, original, loop)
        if source[: len(target)] == target:
            return original, {"status": "unchanged"}
        raw = encode(tool, folder, original, target)
        after = decode(tool, folder, raw, loop)
        if not loop:
            mixed = retain_segments(original, raw, source, target, after)
            if mixed != raw:
                raw = mixed
                after = decode(tool, folder, raw, loop)
        goal = target + target[loop[0] * 2 :] if loop else target
        report = quality(source, goal, after)
        return (raw if report["status"] == "changed" else original), report


def input_slots(edits):
    """Accept a sparse tree, one named sample, a Studio master library, or explicit IDs."""
    if isinstance(edits, dict):
        slots = {key: (Path(path), None) for key, path in edits.items()}
    else:
        path = Path(edits)
        index = path if path.name == "index.json" else path / "index.json"
        if index.is_file():
            library = json.loads(index.read_bytes())
            if library.get("version") != 1 or not isinstance(
                library.get("tracks"), dict
            ):
                raise ValueError("Expected a Studio master index")
            slots = {}
            for key, track in library["tracks"].items():
                if not key.startswith("audio:bank:"):
                    continue
                if not re.fullmatch(r"engine/[0-9a-f]{64}\.wav", track["engine"]):
                    raise ValueError(f"{key}: invalid engine WAV path")
                slots[key] = (index.parent / track["engine"], track)
        else:
            folder = path / "banks" if (path / "banks").is_dir() else path
            files = [folder] if folder.is_file() else sorted(folder.rglob("*.wav"))
            slots = {}
            for file in files:
                if file.parent.name != "samples" or not re.fullmatch(
                    r"vag[0-9]{3}\.wav", file.name
                ):
                    raise ValueError(f"Expected BANK/samples/vagNNN.wav: {file}")
                key = f"audio:bank:{file.parent.parent.name}#{int(file.stem[3:])}"
                if key in slots:
                    raise ValueError(f"Duplicate sample {key}")
                slots[key] = (file, None)
    if not slots:
        raise ValueError("No bank WAVs found")
    grouped = {}
    for key, item in slots.items():
        match = SLOT.fullmatch(key)
        if not match:
            raise ValueError(f"Invalid bank sample ID: {key}")
        grouped.setdefault(match[1], {})[int(match[2])] = item
    return grouped


def read_edit(root, name, sample, path, track):
    if path.stat().st_size > MAX_PAYLOAD * 4 or path.is_symlink():
        raise ValueError(f"Expected a local PCM WAV: {path}")
    data = path.read_bytes()
    if track is not None:
        source = (
            root
            / "work/t2-prepared/audio/banks"
            / name
            / "samples"
            / f"vag{sample.slot:03}.wav"
        )
        if (
            track.get("rate") != RATE
            or track.get("channels") != 1
            or track.get("frames") != sample.frames
            or track.get("loop") != (list(sample.loop) if sample.loop else None)
            or digest(source.read_bytes()) != track.get("source_sha256")
            or digest(data) != track.get("engine_sha256")
        ):
            raise ValueError("Mismatched master or source WAV")
    check_markers(data, sample.loop)
    return pcm(data, sample.frames)


def cook(root, name, slots, converter):
    bank = load_bank(root, name)
    body = bytearray(bank.body)
    samples = {s.slot: s for s in bank.samples}
    missing = slots.keys() - samples.keys()
    if missing:
        raise ValueError(f"{name}: unknown or empty VAG slots {sorted(missing)}")
    tracks = {}
    for slot, (file, track) in sorted(slots.items()):
        key = f"audio:bank:{name}#{slot}"
        sample = samples[slot]
        span = slice(sample.offset, sample.offset + sample.size)
        try:
            target = read_edit(root, name, sample, file, track)
            data, stats = converter(bank.body[span], target)
        except (ValueError, OSError) as exc:
            raise ValueError(f"{key}: {exc}") from exc
        if len(data) != sample.size or data[1::BLOCK] != bank.body[span][1::BLOCK]:
            raise ValueError(f"{key}: invalid ADPCM frame count or flags")
        body[span] = data
        tracks[key] = {
            **stats,
            "frames": sample.frames,
            "loop": sample.loop,
            "offset": sample.offset,
            "bytes": sample.size,
        }
    return bank, bytes(body), tracks


def entries(rows):
    if not 0 < len(rows) <= 2048 or sum(len(data) for _, data in rows) > 128 * 1024**2:
        raise ValueError("Enhanced asset count or batch limit exceeded")
    files = {}
    manifest = []
    for bank, data in rows:
        path = f"assets/banks/{bank.name}.vb"
        manifest.append(
            f'[[entries]]\narchive = "{bank.archive}"\nentry = {bank.entry}\nsha256 = "{digest(bank.body)}"\nfile = "{path}"\n'
        )
        files[path] = data
    files["assets/entries.toml"] = "\n".join(manifest).encode()
    if len(files["assets/entries.toml"]) > MAX_PAYLOAD:
        raise ValueError("Enhanced manifest limit exceeded")
    return files


def build(
    root: Path,
    edits: Path | dict[str, Path],
    output: Path,
    *,
    granular=False,
    jobs=4,
    tool=None,
) -> dict:
    """Stage selected edits into a fresh private output folder. Return its report."""
    if output.exists() and (not output.is_dir() or any(output.iterdir())):
        raise ValueError("Choose a fresh output directory")
    if jobs < 1:
        raise ValueError("Expected at least one worker")
    executable = paths.bof3_tool(tool)
    if not executable:
        raise ValueError("Provide the bof3 assets CLI with --tool")
    groups = input_slots(edits)

    # Many EMI files contain copies of the same instruments.
    @lru_cache(maxsize=2048)
    def converter(original, target):
        return convert(executable, original, target)

    def process(name):
        return cook(root, name, groups[name], converter)

    tracks = {}
    banks = {}
    rows = []
    seen = set()
    with ThreadPoolExecutor(max_workers=jobs) as pool:
        for bank, data, metrics in pool.map(process, sorted(groups)):
            key = (bank.archive, bank.entry)
            if key in seen:
                raise ValueError(f"Duplicate bank body: {key}")
            seen.add(key)
            tracks.update(metrics)
            changed = sum(row["status"] == "changed" for row in metrics.values())
            banks[bank.name] = {
                "archive": bank.archive,
                "entry": bank.entry,
                "bytes": len(data),
                "source_sha256": digest(bank.body),
                "output_sha256": digest(data),
                "edited": len(metrics),
                "changed": changed,
            }
            if changed:
                rows.append((bank, data))
    converter.cache_clear()
    counts = {}
    for row in tracks.values():
        status = row["status"]
        counts[status] = counts.get(status, 0) + 1
    report = {
        "version": 1,
        "pack": "banks.pk4" if rows else None,
        "changed_banks": len(rows),
        "counts": counts,
        "banks": banks,
        "tracks": tracks,
    }
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as temp:
        stage = Path(temp) / "stage"
        stage.mkdir()
        if rows:
            write_pack(stage / "banks.pk4", entries(rows))
        if granular and rows:
            (stage / "by-bank").mkdir()
            for bank, data in rows:
                path = f"by-bank/{bank.name}.pk4"
                banks[bank.name]["pack"] = path
                write_pack(stage / path, entries([(bank, data)]))
        (stage / "index.json").write_text(
            json.dumps(report, indent=2, sort_keys=True) + "\n"
        )
        stage.replace(output)
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "root", type=Path, help="Studio project with extracted disc and prepared WAVs"
    )
    parser.add_argument(
        "edits",
        type=Path,
        help="Bank WAV tree, single BANK/samples/vagNNN.wav or mastered library",
    )
    parser.add_argument("output", type=Path, help="New private output folder")
    parser.add_argument("--sample-id", help="Map a single WAV to audio:bank:NAME#SLOT")
    parser.add_argument("--tool", type=Path, help="bof3 command-line executable")
    parser.add_argument("--jobs", type=int, default=4)
    parser.add_argument(
        "--granular",
        action="store_true",
        help="Also emit one independent PK4 per changed bank",
    )
    args = parser.parse_args()
    try:
        report = build(
            args.root,
            {args.sample_id: args.edits} if args.sample_id else args.edits,
            args.output,
            granular=args.granular,
            jobs=args.jobs,
            tool=args.tool,
        )
    except (ValueError, KeyError, OSError) as exc:
        parser.error(str(exc))
    print(report["counts"], f"{report['changed_banks']} changed banks")
    if report["pack"]:
        print(f'Enhanced --asset-pack "{args.output / report["pack"]}"')
    else:
        print("Original bytes retained for every sample. No asset pack needed.")


if __name__ == "__main__":
    main()
