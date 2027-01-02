"""Render matched, local audio experiments. No game files or launch profiles change."""

import argparse
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

import numpy as np
from scipy.signal import butter, resample_poly, sosfiltfilt, welch

# The ComfyUI worker uses its own interpreter, which need not have libsndfile.
WORKER = __name__ == "__main__" and sys.argv[1:2] == ["--vae-worker"]
if not WORKER:
    import soundfile as sf

    from ..audio import WAV
    from ..paths import studio_root
    from ..project import indexes
    from .mastering import RATE, Settings, convert, level, peak, process, rms, sha

EXAMPLES = {
    "music": ["audio:music:BGM143#0", "audio:music:BGM000#0", "audio:music:BGM002#0"],
    "xa": [f"audio:xa:S_XA00#ch0@{i}" for i in (0, 1008, 2304)],
    "sfx": [
        "audio:bank:battle_batl_end#1",
        "audio:bank:battle_battle_slot0#5",
        "audio:bank:battle_battle_slot0#7",
    ],
    "voice": [
        "audio:xa:VOICE#ch0@0",
        "audio:xa:MAGIC00#ch0@0",
        "audio:xa:MAGIC00#ch0@704",
    ],
}
DIGESTS = {
    "lq.rnnn": "1957528b752799fddf06270bc5469af7cf54c3badc358544ae2abed730943ff9",
    "mp.rnnn": "4e84a448a4baf937992aaf4d10c8258007ec5d24219b6647dfd5fb4b563ad231",
    "flash.onnx": "e255c76b227f16f7f392cc43677c38bd2c5aa129f042a2ba3eb03fb29e470c7a",
    "stable_audio_3_small_sfx.safetensors": "ed9cf1b6172f1a8c2921a9560c21109ff3239524563ced9dce6dcdef41e2f515",
}
FILTERS = {
    "fft": "afftdn=nr=8:nf=-36",
    "wavelet": "afwtdn=sigma=0.007",
    "voice-net": "arnndn=m=lq.rnnn",
    "general-net": "arnndn=m=mp.rnnn",
}


def checked(path):
    if path.name not in DIGESTS or sha(path) != DIGESTS[path.name]:
        raise ValueError(f"Unrecognized model {path.name}")
    return path


def vae_worker(base, folder, checkpoint):
    """Measure only the local Stable Audio 3 Small SFX codec, with no diffusion."""
    sys.path.insert(0, str(base / "ComfyUI"))
    import comfy.cli_args
    import safetensors
    import torch

    comfy.cli_args.args.cpu = True
    torch.set_num_threads(3)
    from comfy.ldm.audio.vae_sa3 import SA3AudioVAE

    with safetensors.safe_open(checkpoint, framework="pt", device="cpu") as data:
        prefix = "pretransform.model."
        names = data.keys()
        weights = {
            k.removeprefix(prefix): data.get_tensor(k)
            for k in names
            if k.startswith(prefix)
        }
    model = SA3AudioVAE(
        channels=128,
        transformer_depths=6,
        sinusoidal_blocks=0,
        sliding_window=None,
        decoder_conv_mapping=True,
        chunk_size=32,
        chunk_midpoint_shift=True,
        device="cpu",
        dtype=torch.float32,
    )
    model.load_state_dict(weights, strict=True)
    model.eval()
    with torch.inference_mode():
        for path in sorted(folder.glob("source*.npy")):
            signal = np.load(path, allow_pickle=False)
            stereo = np.broadcast_to(signal, (len(signal), 2))
            x = resample_poly(stereo, 147, 160, axis=0)
            padded = np.pad(x, ((0, -len(x) % 4096), (0, 0)))
            torch.manual_seed(42)
            tensor = torch.from_numpy(padded.T.copy()).float().unsqueeze(0)
            y = model.decode(model.encode(tensor))[0].numpy().T[: len(x)]
            if signal.shape[1] == 1:
                y = y.mean(axis=1, keepdims=True)
            out = resample_poly(y.astype(float), 160, 147, axis=0)
            np.save(path.with_suffix(".out.npy"), out[: len(signal)])


def autoencoder(base, checkpoint, signals):
    with tempfile.TemporaryDirectory() as work:
        paths = [Path(work) / f"source{i}.npy" for i in range(len(signals))]
        for path, signal in zip(paths, signals, strict=True):
            np.save(path, signal)
        subprocess.run(
            [
                base / ".venv/bin/python",
                "-B",
                "-m",
                "studio.media.audio_trials",
                "--vae-worker",
                base,
                work,
                checked(checkpoint),
            ],
            env=dict(os.environ, CUDA_VISIBLE_DEVICES=""),
            check=True,
        )
        return [np.load(p.with_suffix(".out.npy"), allow_pickle=False) for p in paths]


def filtered(audio, expression, folder=None, delay=0):
    # Pre-roll allows filters to settle. Tail padding retains late samples after
    # compensating the measured transform delay. No source-derived time shifts.
    fmt = ["-f", "f32le", "-ar", str(RATE), "-ac", str(audio.shape[1])]
    pad = RATE // 5
    padded = np.pad(audio, ((pad, pad), (0, 0)))
    result = subprocess.run(
        [
            "ffmpeg",
            "-v",
            "error",
            "-filter_threads",
            "1",
            *fmt,
            "-i",
            "pipe:0",
            "-af",
            expression,
            *fmt,
            "pipe:1",
        ],
        input=padded.astype("<f4").tobytes(),
        capture_output=True,
        cwd=folder,
        check=True,
    )
    y = np.frombuffer(result.stdout, dtype="<f4").reshape(-1, audio.shape[1])
    start = pad + delay
    return y[start : start + len(audio)].astype(float)


def calibrate(expression, folder=None):
    pulse = np.zeros((RATE, 1))
    pulse[RATE // 2] = 0.7
    out = filtered(pulse, expression, folder)
    delay = int(np.argmax(np.abs(out))) - RATE // 2
    if not 0 <= delay < RATE // 5 or peak(out) < 1e-5:
        raise ValueError("Unreliable filter delay measurement")
    return delay


def flash_model(path):
    import onnxruntime as ort

    config = ort.SessionOptions()
    config.intra_op_num_threads = 2
    model = ort.InferenceSession(
        checked(path).read_bytes(), config, providers=["CPUExecutionProvider"]
    )
    return model, ort.__version__


def upsample(low, model):
    # This graph normalizes each example and expects a single-channel batch.
    # Restore the relative peak of each input channel before linked matching.
    def channel(x):
        if not np.any(x):
            return np.zeros(len(x) * 3)
        y = model.run(["reconstruction"], {"audio_values": x[None].astype("f")})[0][0]
        if len(y) != 3 * len(x) or not np.isfinite(y).all() or not peak(y):
            raise ValueError("Invalid upsampler output")
        return y * peak(x) / peak(y)

    return np.column_stack([channel(x) for x in low.T])


def si_sdr(reference, signal):
    """Linked-channel scale-invariant SDR in dB. Values capped at ±160 dB."""
    power = np.mean(reference * reference)
    if not power:
        raise ValueError("Need a non-silent reference")
    target = reference * (np.mean(reference * signal) / power)
    if not np.any(target):
        return -160.0
    return min(160.0, level(rms(target) / max(rms(signal - target), 1e-15)))


def match(signals):
    """One RMS target and a common peak safety margin for all auditions."""
    reference = signals["source"]
    if not np.isfinite(reference).all() or rms(reference) < 1e-6:
        raise ValueError("Invalid reference")
    scaled = {}
    for key, x in signals.items():
        if x.shape != reference.shape or not np.isfinite(x).all() or rms(x) < 1e-9:
            raise ValueError(f"Invalid candidate {key}")
        scaled[key] = x * (rms(reference) / rms(x))
    gain = min(1.0, 0.95 / max(peak(x) for x in scaled.values()))
    return {key: x * gain for key, x in scaled.items()}


def hiss(samples, seed):
    noise = np.random.default_rng(seed).standard_normal(samples.shape)
    return samples + noise * (rms(samples) * 0.1 / rms(noise))


def upper_band(signal):
    """Energy share from 9 to 15 kHz, above the 16 kHz input's Nyquist limit."""
    hz, power = welch(signal, RATE, nperseg=min(1024, len(signal)), axis=0)
    total = power.sum()
    if not total:
        return -160.0
    share = power[(hz >= 9000) & (hz <= 15000)].sum() / total
    return level(np.sqrt(share))


def render(signals, folder):
    folder.mkdir(parents=True, exist_ok=True)
    matched = match(signals)
    reference = matched["source"]
    metrics = {}
    for name, x in matched.items():
        output = folder / (name + ".flac")
        sf.write(output, x, RATE, subtype="PCM_24")
        decoded, rate = sf.read(output, always_2d=True)
        if (
            rate != RATE
            or decoded.shape != reference.shape
            or peak(decoded - x) > 2**-22
        ):
            raise ValueError(f"Incorrect FLAC export for {name}")
        metrics[name] = {
            "si_sdr_db": si_sdr(reference, x),
            "delta_rms_dbfs": level(rms(reference - x)),
            "upper_band_db": upper_band(decoded),
            "level_before_matching_db": level(
                rms(signals[name]) / rms(signals["source"])
            ),
            "rms_dbfs": level(rms(decoded)),
            "peak_dbfs": level(peak(decoded)),
            "sha256": sha(output),
        }
    return metrics


def excerpt(root, row, metadata, seconds):
    wav = row["wav"]
    if not WAV.fullmatch(wav):
        raise ValueError("Invalid source path")
    path = root / "work/t2-prepared/audio" / wav
    if sha(path) != metadata["source_sha256"]:
        raise ValueError(f"Source changed for {row['id']}")
    native, rate = sf.read(path, frames=int(seconds * row["rate"]), always_2d=True)
    if rate != row["rate"] or native.shape[1] not in (1, 2):
        raise ValueError(f"Unexpected format for {row['id']}")
    source = convert(native, rate)
    master = root / "audio/masters/master" / Path(metadata["master"]).name
    if sha(master) != metadata["master_sha256"]:
        raise ValueError(f"Master changed for {row['id']}")
    studio, master_rate = sf.read(master, frames=len(source), always_2d=True)
    if master_rate != RATE:
        raise ValueError("Expected a 48 kHz Studio master")
    return native, source, studio


def trial(native, rate, source, studio, settings, seed, filters, models, flash):
    noisy = hiss(native, seed)
    signals = {
        "source": source,
        "studio": studio,
        "hiss": convert(noisy, rate),
        "hiss-studio": convert(process(noisy, rate, None, settings), rate),
    }
    for prefix in ("", "hiss-"):
        x = signals["source" if not prefix else "hiss"]
        for name, delay in filters.items():
            y = filtered(x, FILTERS[name], models, delay)
            signals[prefix + name] = y
            if name == "voice-net":
                signals[prefix + "voice-blend"] = 0.8 * x + 0.2 * y
    if flash is not None:
        low = resample_poly(source, 1, 3, axis=0)
        signals["bandlimited"] = resample_poly(low, 3, 1, axis=0)[: len(source)]
        signals["flash"] = upsample(low, flash)[: len(source)]
        # Keep the known low band and add only high frequencies.
        highpass = butter(8, 9000, fs=RATE, btype="highpass", output="sos")
        harmonics = sosfiltfilt(highpass, signals["flash"], axis=0)
        signals["flash-high"] = signals["bandlimited"] + 0.25 * harmonics
    return signals


def run(root, out, seconds, ids, models, comfy, checkpoint):
    if out.resolve().is_relative_to(root.resolve()):
        raise ValueError("Use a separate trial folder outside the Studio project")
    if not 0.25 <= seconds <= 12:
        raise ValueError("Use excerpts between 0.25 and 12 seconds")
    rows = indexes.read(root / "audio/tracks.json", "const studioTracks = ")
    lookup = {r["id"]: r for r in rows}
    metadata = json.loads((root / "audio/masters/index.json").read_text())
    settings = Settings(**metadata["recipe"]["settings"])
    selection = {"custom": ids} if ids else EXAMPLES
    tasks = [
        (f"{group}-{i}", lookup[key], metadata["tracks"][key])
        for group, group_ids in selection.items()
        for i, key in enumerate(group_ids, start=1)
    ]
    signals = [excerpt(root, r, m, seconds) for _, r, m in tasks]
    report = {
        "recipe": metadata["recipe"],
        "trial_script": sha(Path(__file__)),
        "rate": RATE,
        "duration_limit": seconds,
        "ffmpeg": subprocess.check_output(
            ["ffmpeg", "-version"], text=True
        ).splitlines()[0],
        "models": {},
        "examples": {},
    }
    flash = None
    if models:
        for name in ("lq.rnnn", "mp.rnnn", "flash.onnx"):
            if name == "flash.onnx" and not (models / name).is_file():
                continue
            checked(models / name)
            report["models"][name] = DIGESTS[name]
        if "flash.onnx" in report["models"]:
            flash, report["onnxruntime"] = flash_model(models / "flash.onnx")
    filters = {
        name: calibrate(expr, models)
        for name, expr in FILTERS.items()
        if models or "arnndn" not in expr
    }
    report["filters"] = {
        name: {"delay": delay, "expression": FILTERS[name]}
        for name, delay in filters.items()
    }
    if comfy:
        vae = autoencoder(
            comfy.resolve(), checkpoint.resolve(), [x[1] for x in signals]
        )
        report["models"][checkpoint.name] = DIGESTS[checkpoint.name]
    for i, (name, row, meta) in enumerate(tasks):
        native, source, studio = signals[i]
        seed = 4200 + i
        candidates = trial(
            native, row["rate"], source, studio, settings, seed, filters, models, flash
        )
        if comfy:
            candidates["sa3-codec"] = vae[i]
        report["examples"][name] = {
            "id": row["id"],
            "source_sha256": meta["source_sha256"],
            "master_sha256": meta["master_sha256"],
            "rate": row["rate"],
            "seed": seed,
            "frames48": len(source),
            "channels": source.shape[1],
            "loop": meta["loop"],
            "metrics": render(candidates, out / name),
        }
        print(name, row["id"], len(candidates), "renders", flush=True)
    playlist = [
        f"{name}/{variant}.flac"
        for name, result in report["examples"].items()
        for variant in result["metrics"]
    ]
    (out / "review.m3u8").write_text("\n".join(playlist) + "\n")
    (out / "report.json").write_text(
        json.dumps(report, indent=2, allow_nan=False) + "\n"
    )
    return report


PUBLIC_TITLES = {
    "music": ["For the Dragons", "Country Living", "Flight"],
    "xa": ["Scene cue 0", "Scene cue 1", "Scene cue 2"],
    "sfx": ["Battle end · 1", "Battle bank · 5", "Battle bank · 7"],
    "voice": ["Voice cue 0", "ThundrStrike", "Mind Sword"],
}
PUBLIC_VARIANTS = {
    "source",
    "studio",
    "hiss",
    "hiss-studio",
    "bandlimited",
    "flash",
    "flash-high",
    "sa3-codec",
    *FILTERS,
    "voice-blend",
    *("hiss-" + name for name in (*FILTERS, "voice-blend")),
}


def publish(source, output):
    """Prepare the listening page from the twelve known pilots, excluding local metadata."""
    source = Path(source).resolve(strict=True)
    output = Path(output).resolve()
    if output.is_relative_to(source) or source.is_relative_to(output):
        raise ValueError("Keep the public samples separate from the trial source")
    report = json.loads((source / "report.json").read_text())
    examples = report["examples"]
    if not examples or report["rate"] != RATE:
        raise ValueError("Expected a non-empty 48 kHz trial")
    known = {
        f"{group}-{i}": (key, PUBLIC_TITLES[group][i - 1])
        for group, keys in EXAMPLES.items()
        for i, key in enumerate(keys, 1)
    }
    output.mkdir(parents=True, exist_ok=True)
    rows = []
    with tempfile.TemporaryDirectory(dir=output) as temp:
        stage = Path(temp)
        for name, row in examples.items():
            variants = row["metrics"]
            if name not in known or row["id"] != known[name][0]:
                raise ValueError("Only standard pilot IDs can be shared")
            if not {"source", "studio"} <= variants.keys() <= PUBLIC_VARIANTS:
                raise ValueError("Unexpected trial variants")
            if row["rate"] not in (44100, 37800) or (output / name).is_symlink():
                raise ValueError("Unexpected source or destination")
            frames, channels = row["frames48"], row["channels"]
            if not 512 <= frames <= 12 * RATE or channels not in (1, 2):
                raise ValueError("Unexpected sample dimensions")
            (stage / name).mkdir()
            metrics = {}
            for key, score in variants.items():
                path = source / name / (key + ".flac")
                if path.resolve(strict=True) != path or sha(path) != score["sha256"]:
                    raise ValueError(f"Trial sample changed for {name}/{key}")
                info = sf.info(path)
                if (
                    info.frames,
                    info.channels,
                    info.samplerate,
                    info.format,
                    info.subtype,
                ) != (frames, channels, RATE, "FLAC", "PCM_24"):
                    raise ValueError(f"Unexpected audio for {name}/{key}")
                signal, _ = sf.read(path, dtype="int32", always_2d=True)
                # Re-encode losslessly so stray tags and cover art cannot travel with the PCM.
                sf.write(stage / name / path.name, signal, RATE, subtype="PCM_24")
                starts = np.arange(512) * frames // 512
                amplitude = np.max(np.abs(signal.astype(float)), axis=1)
                peaks = np.maximum.reduceat(amplitude, starts)
                metrics[key] = {
                    "wave": np.rint(peaks * 255 / 2**31).astype(int).tolist(),
                    "rms": float(score["rms_dbfs"]),
                    "peak": float(score["peak_dbfs"]),
                    "high": float(score["upper_band_db"]),
                    "sdr": float(score["si_sdr_db"]),
                }
            rows.append(
                {
                    "key": name,
                    "id": known[name][0],
                    "title": known[name][1],
                    "frames": frames,
                    "channels": channels,
                    "rate": row["rate"],
                    "variants": metrics,
                }
            )
        index = stage / "index.json"
        indexes.write(index, rows)
        for path in stage.glob("*/*.flac"):
            destination = output / path.relative_to(stage)
            destination.parent.mkdir(exist_ok=True)
            path.replace(destination)
        index.replace(output / index.name)
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--publish",
        type=Path,
        help="Prepare a listening folder from completed trials. Requires --out",
    )
    parser.add_argument(
        "--listening",
        action="store_true",
        help="Render standard excerpts and keep only the verified listening library",
    )
    parser.add_argument("--root", type=Path, default=studio_root())
    parser.add_argument("--out", type=Path)
    parser.add_argument("--seconds", type=float, default=4.0)
    parser.add_argument(
        "--id", action="append", dest="ids", help="Track ID, repeatable"
    )
    parser.add_argument(
        "--models",
        type=Path,
        help="Local directory with pinned RNNoise files and optional FlashSR",
    )
    parser.add_argument(
        "--comfy", type=Path, help="Trusted directory containing ComfyUI and .venv"
    )
    parser.add_argument(
        "--checkpoint",
        type=Path,
        default=Path.home()
        / "tools/models/comfyui/checkpoints/stable_audio_3_small_sfx.safetensors",
    )
    args = vars(parser.parse_args())
    source = args.pop("publish")
    if args.pop("listening"):
        if source or args["ids"] or not args["out"]:
            parser.error("--listening needs --out and cannot use --publish or --id")
        output = args.pop("out")
        with tempfile.TemporaryDirectory() as temp:
            trials = Path(temp)
            run(out=trials, **args)
            rows = publish(trials, output)
        print(len(rows), "listening examples")
    elif source:
        if not args["out"]:
            parser.error("--publish requires an explicit --out")
        rows = publish(source, args["out"])
        print(len(rows), "listening examples")
    else:
        args["out"] = args["out"] or Path("build/validation/audio-trials/results")
        run(**args)


if __name__ == "__main__":
    if WORKER:
        vae_worker(*map(Path, sys.argv[2:]))
    else:
        main()
