"""Build reversible-by-selection audio editions without changing prepared assets.

The native WAV retains each recording's frame grid. FLAC stores 24-bit samples
after 48 kHz conversion. The original remains the unprocessed reference.
"""

import argparse
import ctypes
import hashlib
import json
import math
import subprocess
import tempfile
import wave
from concurrent.futures import ThreadPoolExecutor
from ctypes.util import find_library
from dataclasses import asdict, dataclass
from functools import cache
from pathlib import Path
from threading import Lock

import numpy as np
import scipy
import soundfile as sf
from scipy.signal import sosfiltfilt

from ..audio import markers, public_tracks
from ..sources import load_prepared

RATE = 48000
PRECISION = 28
BLOCK_FRAMES = 32768
_probe_lock = Lock()


@dataclass(frozen=True)
class Settings:
    presence: float = 0.9
    treble: float = -0.5
    ceiling: float = -0.3

    def __post_init__(self):
        if not (
            -3 <= self.presence <= 3
            and -3 <= self.treble <= 3
            and -12 <= self.ceiling <= 0
        ):
            raise ValueError(
                "EQ must be within ±3 dB and peak ceiling between -12 and 0 dBFS"
            )


def frames48(n, rate):
    return (n * RATE + rate // 2) // rate


def bell(rate, hz, db):
    # RBJ peaking EQ, Q=0.9. Two passes produce the requested total gain.
    amplitude = 10 ** (db / 80)
    angle = math.tau * hz / rate
    b = -2 * math.cos(angle)
    alpha = math.sin(angle) / 1.8
    a = alpha * amplitude
    c = alpha / amplitude
    return np.array([1 + a, b, 1 - a, 1 + c, b, 1 - c]) / (1 + c)


def rms(x):
    return float(np.sqrt(np.mean(np.square(x), dtype=np.float64)))


def peak(x):
    return max(abs(float(x.min())), abs(float(x.max())))


def level(x):
    return round(20 * math.log10(max(x, 1e-8)), 4)


def process(samples, rate, loop, settings):
    """Match linked-channel RMS, leaving silence and the loop transition intact."""
    if loop and not (0 <= loop[0] < loop[1] <= len(samples)):
        raise ValueError(f"Bad loop {loop} for {len(samples)} frames")
    if (
        len(samples) < 16
        or not np.any(samples)
        or settings.presence == settings.treble == 0
    ):
        restored = samples
    else:
        eq = [bell(rate, 2850, settings.presence), bell(rate, 7600, settings.treble)]
        restored = sosfiltfilt(eq, samples, axis=0, padtype="even")
        # Ramp the EQ difference to zero near each join, including the attack.
        for point in (0, len(samples), *(loop or ())):
            edge = slice(max(0, point - 32), min(len(samples), point + 32))
            distance = np.abs(np.arange(edge.start, edge.stop) - point + 0.5) - 0.5
            mix = np.sin(distance * (math.pi / 64))[:, None] ** 2
            restored[edge] = samples[edge] + mix * (restored[edge] - samples[edge])
        restored *= rms(samples) / rms(restored)
    limit = min(32767 / 32768, 10 ** (settings.ceiling / 20))
    return restored * min(1.0, limit / max(peak(restored), 1e-9))


def _ffmpeg(samples, rate):
    result = subprocess.run(
        [
            "ffmpeg",
            "-v",
            "error",
            "-filter_threads",
            "1",
            "-f",
            "f64le",
            "-ar",
            str(rate),
            "-ac",
            str(samples.shape[1]),
            "-i",
            "pipe:0",
            "-af",
            f"aresample={RATE}:resampler=soxr:precision={PRECISION}",
            "-f",
            "f64le",
            "pipe:1",
        ],
        input=samples.astype("<f8", copy=False).tobytes(),
        capture_output=True,
        check=True,
    )
    return np.frombuffer(result.stdout, dtype="<f8").reshape(-1, samples.shape[1])


@cache
def _swresample():
    """Use the shared FFmpeg library when its public resampling API is available."""
    name = find_library("swresample")
    if not name:
        return None
    pointer = ctypes.c_void_p
    planes = ctypes.POINTER(pointer)
    try:
        lib = ctypes.CDLL(name)
        lib.swr_alloc.argtypes = []
        lib.swr_alloc.restype = pointer
        lib.av_opt_set.argtypes = [
            pointer,
            ctypes.c_char_p,
            ctypes.c_char_p,
            ctypes.c_int,
        ]
        lib.swr_init.argtypes = [pointer]
        lib.swr_convert.argtypes = [pointer, planes, ctypes.c_int, planes, ctypes.c_int]
        lib.swr_free.argtypes = [planes]
        lib.swr_free.restype = None
    except (OSError, AttributeError):
        return None
    return lib


def _resample(lib, samples, rate):
    """One context per recording keeps filter history local to each worker."""
    layout = b"mono" if samples.shape[1] == 1 else b"stereo"
    options = {
        b"in_chlayout": layout,
        b"out_chlayout": layout,
        b"in_sample_fmt": b"dbl",
        b"out_sample_fmt": b"dbl",
        b"in_sample_rate": str(rate).encode(),
        b"out_sample_rate": str(RATE).encode(),
        b"resampler": b"soxr",
        b"precision": str(PRECISION).encode(),
    }
    # One extra frame is allowed by the rounding rule. A second catches overflow.
    output = np.empty((frames48(len(samples), rate) + 2, samples.shape[1]))
    context = ctypes.c_void_p(lib.swr_alloc())
    if not context:
        raise MemoryError("Cannot allocate the FFmpeg resampler")
    try:
        for key, value in options.items():
            if lib.av_opt_set(context, key, value, 0) < 0:
                raise ValueError(f"Unsupported FFmpeg option {key!r}")
        if lib.swr_init(context) < 0:
            raise ValueError("FFmpeg could not initialize SoXR")
        # Bound FFmpeg's intermediate buffers on long cues. Both native sample
        # rates need less than two output frames per input frame.
        n = 0
        for start in range(0, len(samples), BLOCK_FRAMES):
            source = np.ascontiguousarray(
                samples[start : start + BLOCK_FRAMES], dtype=np.float64
            )
            src = ctypes.c_void_p(source.ctypes.data)
            dest = ctypes.c_void_p(output[n:].ctypes.data)
            room = min(len(output) - n, 2 * BLOCK_FRAMES)
            written = lib.swr_convert(
                context, ctypes.byref(dest), room, ctypes.byref(src), len(source)
            )
            if written < 0:
                raise ValueError(f"FFmpeg resampling failed ({written})")
            n += written
        # Null input drains the delayed filter tail.
        dest = ctypes.c_void_p(output[n:].ctypes.data)
        tail = lib.swr_convert(context, ctypes.byref(dest), len(output) - n, None, 0)
        if tail < 0:
            raise ValueError(f"FFmpeg resampler flush failed ({tail})")
        return output[: n + tail]
    finally:
        lib.swr_free(ctypes.byref(context))


@cache
def _compatible_library(rate, channels):
    # The executable can be a different build from the system library. Check a
    # broadband signal including the filter tail before trusting it with a master.
    lib = _swresample()
    if lib is None:
        return None
    probe = np.random.default_rng(42).uniform(-1, 1, (BLOCK_FRAMES + 127, channels))
    try:
        output = _resample(lib, probe, rate)
    except ValueError:
        return None
    return lib if np.array_equal(output, _ffmpeg(probe, rate)) else None


def convert(samples, rate):
    """Use SoX very high quality precision and keep the original time origin."""
    channels = samples.shape[1]
    lib = None
    if samples.ndim == 2 and rate in (37800, 44100) and channels in (1, 2):
        # Concurrent cache misses would start one probe process per worker.
        with _probe_lock:
            lib = _compatible_library(rate, channels)
    out = _resample(lib, samples, rate) if lib else _ffmpeg(samples, rate)
    target = frames48(len(samples), rate)
    if abs(len(out) - target) > 1:
        raise ValueError(f"Unexpected resampler length {len(out)} vs {target}")
    if len(out) < target:
        return np.pad(out, ((0, 1), (0, 0)))
    return out[:target]


def sha(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def export(dest, pcm, rate, loop):
    """Verify decoded PCM against the quantized buffer before publishing."""
    with tempfile.TemporaryDirectory(dir=dest.parent) as temp:
        path = Path(temp) / dest.name
        if dest.suffix == ".wav":
            with wave.open(str(path), "wb") as target:
                target.setparams((pcm.shape[1], 2, rate, 0, "NONE", "not compressed"))
                target.writeframes(pcm.astype("<i2", copy=False).tobytes())
        else:
            sf.write(path, pcm, rate, subtype="PCM_24")
            if loop:
                subprocess.run(
                    [
                        "metaflac",
                        f"--set-tag=LOOPSTART={loop[0]}",
                        f"--set-tag=LOOPLENGTH={loop[1] - loop[0]}",
                        str(path),
                    ],
                    check=True,
                )
        decoded, actual_rate = sf.read(path, dtype=pcm.dtype.name, always_2d=True)
        if rate != actual_rate or not np.array_equal(decoded, pcm):
            raise ValueError(f"PCM null test failed for {dest}")
        path.replace(dest)
    return sha(dest)


def render(out, task, settings):
    key, (path, digest, loop) = task
    native = Path("engine") / (key + ".wav")
    master = Path("master") / (key + ".flac")
    original, rate = sf.read(path, dtype="float64", always_2d=True)
    audio = process(original, rate, loop, settings)
    modern = convert(audio, rate)
    modern = modern * min(1.0, 10 ** (settings.ceiling / 20) / max(peak(modern), 1e-9))
    pcm = np.rint(audio * 32768).astype("int16")
    high = np.rint(modern * 8388608).clip(-8388608, 8388607).astype("int32") << 8
    scaled = tuple(frames48(v, rate) for v in loop) if loop else None
    engine_hash = export(out / native, pcm, rate, None)
    master_hash = export(out / master, high, RATE, scaled)
    decoded = pcm / 32768.0
    return key, {
        "source_sha256": digest,
        "engine": native.as_posix(),
        "engine_sha256": engine_hash,
        "master": master.as_posix(),
        "master_sha256": master_hash,
        "rate": rate,
        "channels": original.shape[1],
        "frames": len(original),
        "master_frames": len(high),
        "loop": loop,
        "master_loop": scaled,
        "source_rms": level(rms(original)),
        "rms": level(rms(decoded)),
        "peak": level(peak(decoded)),
        "master_peak": level(peak(modern)),
        "difference_rms": level(rms(decoded - original)),
    }


def cached(out, key, row):
    for name, ext in [("engine", ".wav"), ("master", ".flac")]:
        filename = f"{name}/{key}{ext}"
        if (
            row.get(name) != filename
            or not (out / filename).is_file()
            or sha(out / filename) != row.get(name + "_sha256")
        ):
            return False
    return True


def build(root, out, settings, workers=4, holdout=False):
    base = root.absolute() / "work/t2-prepared"
    prepared = load_prepared(base, "audio", "banks")
    loops = markers(prepared)
    rows = list(public_tracks(prepared, base / "audio", {}))
    if holdout:
        subset = {}
        for row in rows:
            group = (row["group"], row["channels"], row["id"] in loops)
            subset.setdefault(group, []).append(row)
        rows = [
            r
            for group in subset.values()
            for r in sorted(group, key=lambda x: x["frames"])[
                :: max(1, len(group) // 3)
            ]
        ]
    for folder in ("engine", "master"):
        (out / folder).mkdir(parents=True, exist_ok=True)
    index = out / "index.json"
    previous = json.loads(index.read_text()).get("tracks", {}) if index.exists() else {}
    version = subprocess.check_output(["ffmpeg", "-version"], text=True).splitlines()[0]
    recipe = {
        "settings": asdict(settings),
        "ffmpeg": version,
        "scipy": scipy.__version__,
        "numpy": np.__version__,
        "libsndfile": sf.__libsndfile_version__,
        "script": sha(Path(__file__)),
    }
    tasks, ids, results = {}, {}, {}
    for row in rows:
        path = base / "audio" / row["wav"]
        digest = sha(path)
        key = row["id"]
        loop = loops.get(key)
        token = hashlib.sha256(
            json.dumps([recipe, digest, loop], sort_keys=True).encode()
        ).hexdigest()
        if key in ids:
            raise ValueError(f"Duplicate track ID {key}")
        ids[key] = token
        if token in tasks or token in results:
            continue
        if cached(out, token, previous.get(key, {})):
            results[token] = previous[key]
        else:
            tasks[token] = (path, digest, loop)
    print(
        f"{len(ids)} recordings, {len(tasks)} new renders, {len(results)} cached",
        flush=True,
    )
    with ThreadPoolExecutor(max_workers=workers) as pool:
        for i, (token, metadata) in enumerate(
            pool.map(lambda task: render(out, task, settings), tasks.items()), 1
        ):
            results[token] = metadata
            if i % 200 == 0:
                print(f"{i}/{len(tasks)} rendered", flush=True)
    data = {
        "version": 1,
        "master_rate": RATE,
        "recipe": recipe,
        "tracks": {k: results[v] for k, v in ids.items()},
    }
    temp = index.with_suffix(".tmp")
    temp.write_text(json.dumps(data, sort_keys=True, separators=(",", ":")) + "\n")
    temp.replace(index)
    return data


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--out", type=Path)
    parser.add_argument("--jobs", type=int, default=5)
    parser.add_argument(
        "--holdout",
        action="store_true",
        help="Render representatives of every group to a separate holdout directory",
    )
    for field in ("presence", "treble", "ceiling"):
        parser.add_argument(
            "--" + field, type=float, default=getattr(Settings(), field), help="dB"
        )
    args = parser.parse_args()
    root = args.root.resolve()
    out = args.out or root / "audio/masters"
    if args.holdout:
        out = out / "holdout"
    build(
        root,
        out,
        Settings(args.presence, args.treble, args.ceiling),
        args.jobs,
        args.holdout,
    )


if __name__ == "__main__":
    main()
