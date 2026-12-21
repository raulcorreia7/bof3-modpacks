"""Small synthetic opening clocks and proof captures, independent of the game."""

import json
import shutil
import unittest
import zipfile
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

from PIL import Image

from ..media import movies


def probe(fps=30):
    count = 231 * fps // 30
    return {
        "streams": [
            {
                "codec_type": "video",
                "codec_name": "ffv1",
                "width": 320,
                "height": 240,
                "avg_frame_rate": f"{fps}/1",
                "nb_read_frames": str(count),
            },
            {
                "codec_type": "audio",
                "codec_name": "flac",
                "sample_rate": "37800",
                "channels": 2,
            },
        ],
        "frames": [
            {
                "media_type": "video",
                "best_effort_timestamp_time": str(round(n / fps, 3)),
            }
            for n in range(count)
        ],
    }


class Movies(unittest.TestCase):
    @patch.object(movies.subprocess, "check_output")
    def test_source_clocks(self, call):
        for fps in (30, 60):
            data = probe(fps)
            call.return_value = json.dumps(data)
            movies.check_source(Path("test.mkv"), native=fps == 30)
            data["frames"][8]["best_effort_timestamp_time"] = "0.75"
            call.return_value = json.dumps(data)
            with self.assertRaisesRegex(ValueError, "231 or 462"):
                movies.check_source(Path("test.mkv"))

    @patch.object(movies.subprocess, "check_output")
    def test_reject_wrong_geometry_frame_count_and_audio(self, call):
        for index, key, value in [
            (0, "width", 384),
            (0, "nb_read_frames", "229"),
            (0, "sample_aspect_ratio", "4:3"),
            (1, "sample_rate", "48000"),
        ]:
            with self.subTest(key=key):
                data = probe()
                data["streams"][index][key] = value
                call.return_value = json.dumps(data)
                with self.assertRaises(ValueError):
                    movies.check_source(Path("test.mkv"), native=True)

    def test_opening_stream_contract(self):
        header = bytes.fromhex("000001b33c02d018ffffe018")
        intra = bytes.fromhex("000001000008ffff")
        delta = bytes.fromhex("000001000010ffff")
        good = header + intra + delta * 461
        with TemporaryDirectory() as work:
            path = Path(work) / "opening.mpg"
            for data in (good, good + movies.END):
                path.write_bytes(data)
                self.assertEqual(movies.opening_stream(path, 720), good + movies.END)
            for data in (
                good[:-8],
                header + delta * 462,
                good.replace(delta, bytes.fromhex("000001000018ffff"), 1),
                good + movies.END + movies.END,
                good + bytes.fromhex("000001b35a043818ffffe018"),
            ):
                path.write_bytes(data)
                with self.assertRaises(ValueError):
                    movies.opening_stream(path, 720)
            path.write_bytes(good)
            with self.assertRaises(ValueError):
                movies.opening_stream(path, 1080)

    @unittest.skipUnless(
        shutil.which("ffmpeg") and shutil.which("ffprobe"), "requires FFmpeg"
    )
    @patch.object(movies, "TIERS", (720,))
    def test_ffmpeg_cook_preserves_30_and_60_fps_clocks(self):
        with TemporaryDirectory() as work:
            for fps in (30, 60):
                source = Path(work) / f"{fps}.mkv"
                movies.ffmpeg(
                    "-f",
                    "lavfi",
                    "-i",
                    f"color=blue:s=64x48:r={fps}",
                    "-frames:v",
                    str(231 * fps // 30),
                    "-c:v",
                    "ffv1",
                    source,
                )
                pack = source.with_suffix(".pk4")
                movies.cook(source, pack)
                with zipfile.ZipFile(pack) as archive:
                    self.assertIsNone(archive.testzip())
                    data = archive.read("media/movies/opening-720.mpg")
                self.assertEqual(data.count(bytes.fromhex("00000100")), 462)
                self.assertTrue(data.endswith(movies.END))

    def test_descriptions_cover_the_preserved_clock(self):
        cues = movies.CUES
        self.assertEqual(cues[0][0], 0)
        self.assertEqual(cues[-1][1], movies.FRAMES / movies.FPS)
        self.assertEqual([b for _, b, _ in cues[:-1]], [a for a, _, _ in cues[1:]])
        text = movies.subtitles(cues)
        self.assertTrue(text.startswith("WEBVTT\n\n"))
        self.assertIn(" --> 00:00:07.700", text)

    def test_opening_proof_requires_mounted_visible_tier_and_same_transition(self):
        with TemporaryDirectory() as work:
            native = Path(work) / "original"
            enhanced = Path(work) / "enhanced"
            report = {
                "reason": "frames reached",
                "vblanks": 640,
                "images": [{"vblank": 631}],
                "counts": {},
                "audio": {"underruns": 0},
            }
            for folder, color in ((native, "red"), (enhanced, "blue")):
                folder.mkdir()
                (folder / "report.json").write_text(json.dumps(report))
                for tick in (50, 140, 260, 440):
                    Image.new("RGB", (4, 3), color).save(folder / f"shot-{tick}.png")
            (enhanced / "log.txt").write_text(
                "Mounted media/movies/opening.mpg (10 bytes), original XA timing\nOpening repeated 0 fields"
            )
            movies.verify_tier(enhanced, native, 1080)
            with self.assertRaisesRegex(ValueError, "did not play"):
                movies.verify_tier(enhanced, native, 720)
            Image.new("RGB", (4, 3), "red").save(enhanced / "shot-260.png")
            with self.assertRaisesRegex(ValueError, "visible"):
                movies.verify_tier(enhanced, native, 1080)
            report["images"][0]["vblank"] = 620
            (enhanced / "report.json").write_text(json.dumps(report))
            with self.assertRaisesRegex(ValueError, "timing"):
                movies.verify_tier(enhanced, native, 1080)
