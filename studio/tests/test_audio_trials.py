"""Small synthetic fixtures for the optional, offline audio auditions."""

import json
import shutil
import tempfile
import unittest
from importlib.util import find_spec
from pathlib import Path

if not all(find_spec(name) for name in ("numpy", "soundfile", "scipy")):
    raise unittest.SkipTest("Audio auditions need NumPy, SoundFile and SciPy")

import numpy as np
import soundfile as sf

from studio.media import audio_trials as trials
from studio.media.mastering import RATE, frames48, peak, rms


class TrialTests(unittest.TestCase):
    def test_matched_gain_shape_and_bad_audio(self):
        x = np.random.default_rng(42).standard_normal((3000, 2)) * 0.1
        other = x.copy()
        other[160, 1] = -3
        tracks = trials.match({"source": x, "other": other})
        self.assertAlmostEqual(rms(tracks["source"]), rms(tracks["other"]))
        self.assertAlmostEqual(peak(tracks["other"]), 0.95)
        self.assertTrue(
            np.allclose(x / x[0, 0], tracks["source"] / tracks["source"][0, 0])
        )
        for invalid in [np.zeros_like(x), x[:, :1], x[1:], x * np.nan]:
            with self.assertRaises(ValueError):
                trials.match({"source": x, "invalid": invalid})

    def test_known_hiss_and_scale_invariance(self):
        x = np.random.default_rng(13).standard_normal((8192, 1)) * 0.1
        y = trials.hiss(x, 42)
        self.assertAlmostEqual(rms(y - x) / rms(x), 0.1)
        self.assertAlmostEqual(trials.si_sdr(x, y), 20, delta=0.1)
        self.assertAlmostEqual(trials.si_sdr(x, y), trials.si_sdr(x, y * 3))
        np.testing.assert_array_equal(y, trials.hiss(x, 42))

    @unittest.skipUnless(shutil.which("ffmpeg"), "requires FFmpeg")
    def test_latency_compensation_retains_late_stereo_transient(self):
        pulse = np.zeros((4800, 2))
        pulse[-10, 1] = 0.6
        for name in ("fft", "wavelet"):
            expr = trials.FILTERS[name]
            delay = trials.calibrate(expr)
            y = trials.filtered(pulse, expr, delay=delay)
            self.assertEqual(y.shape, pulse.shape)
            self.assertEqual(np.argmax(np.abs(y[:, 1])), len(pulse) - 10)
            self.assertLess(peak(y[:, 0]), 1e-6)

    def test_project_output_and_unknown_weight_rejected(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            model = root / "mp.rnnn"
            model.write_text("invalid model")
            with self.assertRaises(ValueError):
                trials.checked(model)
            with self.assertRaises(ValueError):
                trials.run(root, root / "audio", 1, None, None, None, None)

    def test_high_band_reports_gain_independent_power_share(self):
        time = np.arange(RATE) / RATE
        lower = np.sin(2 * np.pi * 3000 * time)
        upper = np.sin(2 * np.pi * 12000 * time)
        self.assertAlmostEqual(trials.upper_band(upper), 0, places=3)
        self.assertAlmostEqual(
            trials.upper_band((lower + upper) * 0.1), -3.0103, places=3
        )
        self.assertLess(trials.upper_band(lower), -100)

    def test_flash_channel_shape_and_silence(self):
        class FakeSR:
            def run(self, names, data):
                channel = data["audio_values"]
                return [np.repeat(channel, 3, axis=1) * 10]

        x = np.zeros((47, 2))
        x[13, 1] = 0.1
        y = trials.upsample(x, FakeSR())
        np.testing.assert_allclose(y, np.repeat(x, 3, axis=0), atol=1e-7)

    @unittest.skipUnless(shutil.which("ffmpeg"), "requires FFmpeg with SoXR")
    def test_offline_pilot_native_source_unchanged(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder) / "project"
            audio = root / "audio"
            wav = "movie/demo.wav"
            source = root / "work/t2-prepared/audio" / wav
            source.parent.mkdir(parents=True)
            index = audio / "masters/index.json"
            target = index.parent / "master/test.flac"
            target.parent.mkdir(parents=True)
            rate = 37800
            n = rate // 2
            x = np.sin(np.arange(n) * 0.1) * 0.2
            sf.write(source, x, rate)
            sf.write(target, np.repeat(x, 2)[: frames48(n, rate)], RATE)
            metadata = {
                "source_sha256": trials.sha(source),
                "master_sha256": trials.sha(target),
                "master": "master/test.flac",
                "loop": None,
            }
            index.write_text(
                json.dumps({"tracks": {"sample": metadata}, "recipe": {"settings": {}}})
            )
            row = {"id": "sample", "wav": wav, "rate": rate}
            (audio / "tracks.js").write_text(
                "const studioTracks = " + json.dumps([row]) + ";"
            )
            out = Path(folder) / "results"
            report = trials.run(root, out, 1, ["sample"], None, None, None)
            example = report["examples"]["custom-1"]
            self.assertEqual(example["frames48"], frames48(n, rate))
            self.assertEqual(len(example["metrics"]), 8)
            playlist = (out / "review.m3u8").read_text().splitlines()
            self.assertEqual(len(playlist), 8)
            self.assertTrue(all((out / item).is_file() for item in playlist))
            self.assertEqual(trials.sha(source), metadata["source_sha256"])
            self.assertEqual(trials.sha(target), metadata["master_sha256"])
            for track in (out / "custom-1").glob("*.flac"):
                info = sf.info(track)
                self.assertEqual(
                    (info.samplerate, info.frames, info.subtype),
                    (RATE, frames48(n, rate), "PCM_24"),
                )
            source.write_bytes(b"changed")
            with self.assertRaisesRegex(ValueError, "Source changed"):
                trials.run(root, out, 1, ["sample"], None, None, None)

    def test_published_samples_strip_private_fields_and_verify_assets(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp) / "input"
            output = Path(temp) / "public"
            signal = np.sin(np.linspace(0, 20, 4096))[:, None] * 0.5
            metrics = trials.render(
                {"source": signal, "studio": signal}, root / "music-1"
            )
            row = {
                "id": trials.EXAMPLES["music"][0],
                "metrics": metrics,
                "frames48": 4096,
                "channels": 1,
                "rate": 44100,
                "private": "/home/private",
            }
            data = {"examples": {"music-1": row}, "rate": RATE}
            (root / "report.json").write_text(json.dumps(data))
            (root / "private.txt").write_text("private")
            rows = trials.publish(root, output)
            self.assertEqual(len(rows[0]["variants"]["source"]["wave"]), 512)
            raw = (output / "index.json").read_text()
            self.assertNotIn("private", raw)
            self.assertEqual(json.loads(raw), rows)
            self.assertFalse((output / "private.txt").exists())
            np.testing.assert_array_equal(
                sf.read(root / "music-1/source.flac")[0],
                sf.read(output / "music-1/source.flac")[0],
            )
            (root / "music-1/studio.flac").write_bytes(b"bad")
            with self.assertRaisesRegex(ValueError, "changed"):
                trials.publish(root, output)
            metrics["../escape"] = metrics["source"]
            (root / "report.json").write_text(json.dumps(data))
            with self.assertRaisesRegex(ValueError, "variants"):
                trials.publish(root, output)
