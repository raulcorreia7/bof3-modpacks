"""Asset-independent PCM, timing and cache checks for the mastering pipeline."""

import json
import shutil
import subprocess
import tempfile
import unittest
from concurrent.futures import ThreadPoolExecutor
from importlib.util import find_spec
from pathlib import Path
from unittest.mock import patch

if not all(find_spec(name) for name in ("numpy", "soundfile", "scipy")):
    raise unittest.SkipTest("Mastering requires NumPy, SoundFile and SciPy")

import numpy as np
import soundfile as sf

from studio import audio
from studio.media import mastering
from studio.media.mastering import Settings, build, frames48, peak, process, rms


class MasteringTests(unittest.TestCase):
    def test_incompatible_library_uses_cli(self):
        mastering._compatible_library.cache_clear()
        self.addCleanup(mastering._compatible_library.cache_clear)
        samples = np.zeros((441, 1))
        expected = np.ones((480, 1))
        with (
            patch.object(mastering, "_swresample", return_value=object()),
            patch.object(
                mastering, "_resample", return_value=np.zeros_like(expected)
            ) as native,
            patch.object(mastering, "_ffmpeg", return_value=expected),
        ):
            for _ in range(2):
                np.testing.assert_array_equal(
                    mastering.convert(samples, 44100), expected
                )
        native.assert_called_once()

    @unittest.skipUnless(shutil.which("ffmpeg"), "requires FFmpeg with SoXR")
    def test_parallel_resampling_matches_cli_including_the_tail(self):
        rng = np.random.default_rng(591)
        cases = []
        expected = []
        for rate in (37800, 44100):
            for channels in (1, 2):
                if mastering._compatible_library(rate, channels) is None:
                    self.skipTest("No matching shared FFmpeg resampler")
                for frames in (28, 1161, 33001):
                    # SciPy's reverse pass can return a negative-stride view.
                    source = rng.uniform(-0.3, 0.3, (frames, channels))[::-1]
                    cases.append((source, rate))
                    with patch.object(
                        mastering, "_compatible_library", return_value=None
                    ):
                        expected.append(mastering.convert(source, rate))
        with (
            patch.object(
                mastering, "_ffmpeg", side_effect=AssertionError("unexpected CLI call")
            ),
            ThreadPoolExecutor(max_workers=4) as pool,
        ):
            actual = pool.map(lambda args: mastering.convert(*args), cases)
            for reference, converted in zip(expected, actual, strict=True):
                np.testing.assert_array_equal(converted, reference)

    def test_bypass_and_silence_null(self):
        data = np.random.default_rng(42).uniform(-0.2, 0.2, (500, 2))
        np.testing.assert_array_equal(
            process(data, 44100, None, Settings(0, 0, 0)), data
        )
        silent = np.zeros_like(data)
        np.testing.assert_array_equal(process(silent, 37800, None, Settings()), silent)

    def test_conservative_level_phase_and_loop_seam(self):
        data = np.random.default_rng(140).uniform(-0.2, 0.2, (8192, 2))
        improved = process(data, 44100, (501, 6300), Settings())
        self.assertAlmostEqual(rms(data), rms(improved), places=9)
        self.assertGreater(rms(data - improved), 0.0001)
        self.assertLess(rms(data - improved), 0.01)
        seam = [0, 500, 501, 6299, 6300, -1]
        ratios = improved[seam] / data[seam]
        np.testing.assert_allclose(ratios, ratios[0, 0])
        spike = np.zeros((1024, 1))
        spike[512] = 1
        response = process(spike, 37800, None, Settings())
        self.assertEqual(np.argmax(response), 512)
        self.assertLessEqual(peak(response), 10 ** (-0.3 / 20) + 1e-8)

    def test_reject_invalid_settings_and_loop(self):
        with self.assertRaises(ValueError):
            Settings(float("nan"))
        with self.assertRaises(ValueError):
            process(np.ones((500, 1)), 44100, (20, 501), Settings())

    def test_browser_loop_markers_without_masters(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "audio").mkdir()
            parent = root / "work/t2-prepared/audio/music/BGM"
            parent.mkdir(parents=True)
            sidecar = parent / "track.json"
            path = parent / "track.wav"
            sf.write(path, np.zeros(100), 44100)
            prepared = {
                "audio": [
                    {
                        "path": str(path),
                        "sidecar": str(sidecar),
                        "id": "audio:music:test",
                        "group": "music",
                    }
                ]
            }
            with patch.object(audio, "publish_site"):
                audio.web(root, prepared, {})
                self.assertNotIn('"loop"', (root / "audio/tracks.json").read_text())
                sidecar.write_text(
                    json.dumps({"loop_samples": {"LOOPSTART": 15, "LOOPLENGTH": 60}})
                )
                audio.web(root, prepared, {})
                tracks = root / "audio/tracks.json"
                raw = tracks.read_text()
                self.assertEqual(json.loads(raw)[0]["loop"], [15, 75])
                sidecar.write_text(
                    json.dumps({"loop_samples": {"LOOPSTART": 15, "LOOPLENGTH": 90}})
                )
                with self.assertRaisesRegex(ValueError, "Invalid source loop"):
                    audio.web(root, prepared, {})

    @unittest.skipUnless(
        shutil.which("ffmpeg") and shutil.which("metaflac"),
        "requires soxr FFmpeg and metaflac",
    )
    def test_aliases_cache_repair_and_conversion(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            base = root / "work/t2-prepared"
            parent = base / "audio/music/BGM"
            parent.mkdir(parents=True)
            sidecar = parent / "track.json"
            sidecar.write_text(
                json.dumps({"loop_samples": {"LOOPSTART": 150, "LOOPLENGTH": 400}})
            )
            path = parent / "track.wav"
            samples = np.zeros((1161, 2), dtype=np.int16)
            samples[441] = [5000, -15000]
            sf.write(path, samples, 44100)
            rows = [
                {
                    "path": str(path),
                    "sidecar": str(sidecar),
                    "id": f"audio:music:test{i}",
                    "group": "music",
                }
                for i in [1, 2]
            ]
            (base / "prepared.json").write_text(json.dumps({"audio": rows}))
            out = root / "audio/masters"

            def render():
                return build(root, out, Settings(0, 0, 0), workers=1)

            index = render()
            a, b = index["tracks"].values()
            self.assertEqual(a, b)
            native = out / a["engine"]
            master = out / a["master"]
            decoded, rate = sf.read(native, dtype="int16")
            self.assertEqual(rate, 44100)
            np.testing.assert_array_equal(decoded, samples)
            self.assertEqual(sf.info(master).subtype, "PCM_24")
            resampled, rate = sf.read(master)
            self.assertEqual(rate, 48000)
            self.assertEqual(len(resampled), frames48(len(samples), 44100))
            self.assertEqual(np.argmax(resampled[:, 0]), 480)
            loop = subprocess.check_output(
                ["metaflac", "--show-tag=LOOPSTART", master], text=True
            ).strip()
            self.assertEqual(loop, "LOOPSTART=163")
            stamp = master.stat().st_mtime_ns
            self.assertEqual(render(), json.loads(json.dumps(index)))
            self.assertEqual(master.stat().st_mtime_ns, stamp)
            native.write_bytes(b"damaged")
            self.assertEqual(render(), index)
