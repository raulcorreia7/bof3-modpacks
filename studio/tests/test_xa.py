"""XA sector identity, PCM preservation and optional retail playback checks."""

import hashlib
import json
import os
import subprocess
import tempfile
import unittest
import wave
import zipfile
from pathlib import Path

from pack_writer import write_pack

from ..media import xa


class XaTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.wav = self.root / "source.wav"
        self.header = bytes([1, 1, 0x64, 1]) * 2
        self.raw = self.header + bytes(xa.SECTOR - 8)
        self.cue = xa.Cue("audio:movie:capcom30", 1, range(1))
        self.stream = "LOGO/CAPCOM30.STR"

    def audio(self, pcm, channels=2, rate=37800):
        with wave.open(str(self.wav), "wb") as target:
            target.setparams((channels, 2, rate, 0, "NONE", "not compressed"))
            target.writeframes(pcm)

    def test_cue_id_matches_stream_channel_and_start(self):
        folder = self.root / "audio/xa-cues/SCE_XA"
        folder.mkdir(parents=True)
        path = folder / "voice.cue.json"
        row = {
            "id": "xa:VOICE#ch4@4",
            "path": "BIN/SCE_XA/VOICE.STR",
            "channel": 4,
            "first_sector": 4,
            "last_sector": 20,
            "sector_count": 2,
        }
        path.write_text(json.dumps(row))
        (cue,) = xa.windows(self.root)[row["path"]]
        self.assertEqual(list(cue.sectors), [4, 20])
        for change in ({"channel": 3}, {"last_sector": 19}, {"sector_count": 1}):
            path.write_text(json.dumps(row | change))
            with self.assertRaises(ValueError):
                xa.windows(self.root)

    def test_exact_native_order_and_key(self):
        self.assertEqual(xa.fingerprint(b"hello"), 0xA430D84680AABD0B)
        pcm = bytes(range(256)) * 63
        self.audio(pcm)
        raw = self.raw + bytes(7 * xa.SECTOR) + self.raw
        cue = xa.movie_cue(raw)
        packets = list(xa.packets(self.stream, raw, cue, self.wav))
        self.assertEqual(
            [key.split("/")[-1][:8] for key, _ in packets], ["00000000", "00000008"]
        )
        self.assertEqual(b"".join(data for _, data in packets), pcm)

    def test_reject_wrong_channel_duration_rate_and_sector(self):
        pcm = bytes(8064)
        for data, channels, rate, raw in (
            (pcm, 1, 37800, self.raw),
            (pcm, 2, 44100, self.raw),
            (pcm[:-4], 2, 37800, self.raw),
            (pcm, 2, 37800, self.raw[:-1]),
            (pcm, 2, 37800, bytes(xa.SECTOR)),
        ):
            self.audio(data, channels, rate)
            with self.assertRaises(ValueError):
                list(xa.packets(self.stream, raw, self.cue, self.wav))

    def test_pack_is_reproducible_and_prior_export_survives_invalid_input(self):
        disc = self.root / "t1-extracted/disc/LOGO"
        disc.mkdir(parents=True)
        (disc / "CAPCOM30.STR").write_bytes(self.raw)
        self.audio(bytes(8064))
        name = "engine/" + "a" * 64 + ".wav"
        (self.root / "engine").mkdir()
        self.wav.rename(self.root / name)
        index = self.root / "index.json"
        index.write_text(json.dumps({"tracks": {self.cue.id: {"engine": name}}}))
        output = self.root / "out"
        first = xa.build(self.root, self.root, output, ["movie"])
        self.assertEqual(first, xa.build(self.root, self.root, output, ["movie"]))
        record = first["packs"][0]
        path = output / record["file"]
        with zipfile.ZipFile(path) as pack:
            self.assertIn(xa.MARKER, pack.namelist())
            self.assertEqual(len(pack.namelist()), 2)
        index.write_text(
            json.dumps({"tracks": {self.cue.id: {"engine": "../outside.wav"}}})
        )
        with self.assertRaises(ValueError):
            xa.build(self.root, self.root, output, ["movie"])
        self.assertEqual(
            hashlib.sha256(path.read_bytes()).hexdigest(), record["sha256"]
        )

    def test_partial_recook_keeps_other_verified_groups_in_index(self):
        disc = self.root / "t1-extracted/disc"
        voice = "BIN/SCE_XA/VOICE.STR"
        for stream in (self.stream, voice):
            (disc / stream).parent.mkdir(parents=True)
            (disc / stream).write_bytes(self.raw)
        sidecars = self.root / "t2-prepared/audio/xa-cues/SCE_XA"
        sidecars.mkdir(parents=True)
        row = {
            "id": "xa:VOICE#ch1@0",
            "path": voice,
            "channel": 1,
            "first_sector": 0,
            "last_sector": 0,
            "sector_count": 1,
        }
        (sidecars / "voice.cue.json").write_text(json.dumps(row))
        self.audio(bytes(8064))
        (self.root / "engine").mkdir()
        name = "engine/" + "a" * 64 + ".wav"
        self.wav.rename(self.root / name)
        tracks = {key: {"engine": name} for key in (self.cue.id, "audio:" + row["id"])}
        (self.root / "index.json").write_text(json.dumps({"tracks": tracks}))
        output = self.root / "packs"
        original = xa.build(self.root, self.root, output, ["movie", "voice"])
        self.assertEqual(len(original["packs"]), 2)
        for group in ("movie", "voice"):
            self.assertEqual(xa.build(self.root, self.root, output, [group]), original)
        (output / "xa-voice-01.pk4").write_bytes(b"damaged")
        with self.assertRaisesRegex(ValueError, "checksum"):
            xa.build(self.root, self.root, output, ["movie"])
        self.assertEqual(json.loads((output / "index.json").read_text()), original)

    @unittest.skipUnless(
        all(os.getenv(k) for k in ("XA_BINARY", "BOF3_DISC", "XA_MOVIE_PACK")),
        "needs Enhanced, private disc and generated XA movie pack",
    )
    def test_retail_movie_audio_survives_opening_pack_mount(self):
        # The MPEG-1 fixture has a visible test colour and no sound stream.
        clip = subprocess.run(
            [
                "ffmpeg",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=c=olive:s=960x720:r=60",
                "-frames:v",
                "462",
                "-c:v",
                "mpeg1video",
                "-bf",
                "0",
                "-g",
                "12",
                "-f",
                "mpeg1video",
                "pipe:1",
            ],
            check=True,
            capture_output=True,
        ).stdout
        end = bytes.fromhex("000001b7")
        picture = self.root / "picture.pk4"
        write_pack(
            picture, {"media/movies/opening-720.mpg": clip.removesuffix(end) + end}
        )
        audio = Path(os.environ["XA_MOVIE_PACK"])

        def play(name, *packs, vanilla=False):
            folder = self.root / name
            (folder / "mods").mkdir(parents=True)
            (folder / "saves").mkdir()
            env = dict(
                os.environ,
                BOF3_SAVE_DIR=str(folder / "saves"),
                XDG_CONFIG_HOME=str(folder),
                SDL_VIDEO_DRIVER="offscreen",
                SDL_AUDIO_DRIVER="dummy",
            )
            out = folder / "audio.wav"
            cmd = [
                os.environ["XA_BINARY"],
                "--headless",
                "--set",
                "qol.skip_logo=false",
                "--mods-dir",
                folder / "mods",
                "--opening-tier",
                "720",
                "--out",
                folder,
                "--audio-out",
                out,
                "--frames",
                "1350",
                "--shot",
                "160,1260",
            ]
            if vanilla:
                cmd.append("--vanilla")
            for pack in packs:
                cmd.extend(["--pack", pack])
            subprocess.run(
                [*cmd, os.environ["BOF3_DISC"]],
                check=True,
                capture_output=True,
                env=env,
                timeout=60,
            )
            with wave.open(str(out), "rb") as wav:
                pcm = wav.readframes(wav.getnframes())
            return (
                pcm,
                (folder / "shot-160.png").read_bytes(),
                (folder / "shot-1260.png").read_bytes(),
            )

        original = play("original")
        replaced = play("replaced", audio)
        both = play("both", picture, audio)
        self.assertEqual(original, play("vanilla", audio, vanilla=True))
        self.assertNotEqual(original[0], replaced[0])
        self.assertEqual(len(original[0]), len(replaced[0]))
        self.assertEqual(original[1:], replaced[1:])
        self.assertEqual(replaced[0], both[0])
        self.assertNotEqual(replaced[1], both[1])
        self.assertEqual(replaced[2], both[2])
