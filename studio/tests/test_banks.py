"""Private VAB body replacements preserve SPU boundaries and header authority."""

import json
import struct
import tempfile
import tomllib
import unittest
import wave
from pathlib import Path
from unittest.mock import patch
from zipfile import ZipFile

import numpy as np

from ..media import banks


def block(flag, value=0):
    return bytes([0, flag]) + bytes([value]) * 14


FIRST = block(0) + block(4, 17) + block(1, 34) + block(7)
LOOP = block(0) + block(6, 17) + block(3, 34)
BODY = FIRST + LOOP


def emi():
    data = bytearray(8192)
    struct.pack_into("<II8s", data, 0, 2, 1, b"MATH_TBL")
    struct.pack_into("<II4xH", data, 16, 2592, 4, 6)
    struct.pack_into("<II4xH", data, 32, len(BODY), 4, 7)
    struct.pack_into("<4sI4xI6xH", data, 2048, b"pBAV", 7, 2592 + len(BODY), 3)
    struct.pack_into("<HHH", data, 2048 + 2082, len(FIRST) // 8, 0, len(LOOP) // 8)
    data[6144 : 6144 + len(BODY)] = BODY
    return data


def write_wav(path, pcm):
    path.parent.mkdir(parents=True, exist_ok=True)
    with wave.open(str(path), "wb") as file:
        file.setparams((1, 2, 44100, 0, "NONE", "not compressed"))
        file.writeframes(pcm)


class Banks(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.output = self.root / "output"
        self.path = self.root / "work/t1-extracted/disc/BIN/ETC/TEST.EMI"
        self.path.parent.mkdir(parents=True)
        self.path.write_bytes(emi())
        self.bank = self.root / "work/t2-prepared/audio/banks/etc_test"
        self.bank.mkdir(parents=True)
        self.sidecar = self.bank / "bank.vab.json"
        records = [
            {
                "index": 1,
                "offset": 0,
                "size": 64,
                "loop_start": None,
                "loop_end": None,
                "file": "samples/vag001.wav",
            },
            {
                "index": 3,
                "offset": 64,
                "size": 48,
                "loop_start": 28,
                "loop_end": 84,
                "file": "samples/vag003.wav",
            },
        ]
        self.sidecar.write_text(
            json.dumps(
                {
                    "header": "0.vh",
                    "body": "1.vb",
                    "source": "BIN/ETC/TEST.EMI",
                    "samples": records,
                }
            )
        )
        self.sample = self.bank / "samples/vag003.wav"
        write_wav(self.sample, bytes(168))

    def test_header_units_noncontiguous_slots_and_first_end(self):
        bank = banks.load_bank(self.root, "etc_test")
        self.assertEqual(
            bank.samples,
            (banks.Sample(1, 0, 64, 84, None), banks.Sample(3, 64, 48, 84, (28, 84))),
        )
        with self.assertRaisesRegex(ValueError, "empty VAG"):
            banks.cook(self.root, "etc_test", {2: (self.sample, None)}, None)
        with self.assertRaisesRegex(ValueError, "Missing VAG loop"):
            banks.layout(block(3))
        with self.assertRaisesRegex(ValueError, "Missing VAG end"):
            banks.layout(block(0))

    def test_archive_pair_and_markers_must_match(self):
        data = emi()
        data[36] = 7
        with self.assertRaisesRegex(ValueError, "matching VAB"):
            banks.read_entries(data, 1)
        with self.assertRaisesRegex(ValueError, "Wrong VAB"):
            banks.read_entries(emi(), 1, 1)
        meta = json.loads(self.sidecar.read_text())
        meta["samples"][1]["loop_end"] = 0
        self.sidecar.write_text(json.dumps(meta))
        with self.assertRaisesRegex(ValueError, "loop markers"):
            banks.load_bank(self.root, "etc_test")

    def test_malformed_wavs(self):
        with self.assertRaisesRegex(ValueError, "mono PCM16"):
            banks.pcm(self.sample.read_bytes(), 28)
        with self.assertRaisesRegex(ValueError, "Truncated"):
            banks.pcm(self.sample.read_bytes()[:-2], 84)
        smpl = bytearray(60)
        struct.pack_into("<I", smpl, 28, 1)
        struct.pack_into("<II", smpl, 44, 28, 83)
        data = self.sample.read_bytes() + b"smpl" + struct.pack("<I", len(smpl)) + smpl
        banks.check_markers(data, (28, 84))
        with self.assertRaisesRegex(ValueError, "Edited loop"):
            banks.check_markers(data, None)

    def test_noop_skips_encoder(self):
        target = bytes(168)
        with (
            patch.object(banks, "decode", return_value=target),
            patch.object(banks, "encode") as encode,
        ):
            self.assertEqual(
                banks.convert(None, FIRST, target), (FIRST, {"status": "unchanged"})
            )
            encode.assert_not_called()

    def test_gate_and_unrelated_frames(self):
        sample = np.array([0, 2, 4, 8], dtype="<i2").tobytes()
        self.assertEqual(
            banks.quality(sample, bytes(8), sample)["status"], "below-gain"
        )
        self.assertEqual(banks.quality(sample, bytes(8), bytes(8))["status"], "changed")
        original = block(0, 17) + block(1, 17) + block(7)
        candidate = block(0, 34) + block(1, 34) + block(7)
        before = np.full(56, 4096, dtype="<i2")
        after = before * 2
        target = np.concatenate((after[:28], before[28:]))
        self.assertEqual(
            banks.retain_segments(
                original, candidate, before.tobytes(), target.tobytes(), after.tobytes()
            ),
            candidate[:16] + original[16:],
        )

    def test_invalid_master_does_not_create_output(self):
        edit = self.root / "engine" / ("0" * 64 + ".wav")
        write_wav(edit, bytes(168))
        row = {
            "engine": edit.relative_to(self.root).as_posix(),
            "channels": 1,
            "rate": 44100,
            "frames": 84,
            "loop": [28, 84],
            "source_sha256": "bad",
        }
        (self.root / "index.json").write_text(
            json.dumps({"version": 1, "tracks": {"audio:bank:etc_test#3": row}})
        )
        with self.assertRaisesRegex(ValueError, "Mismatched master"):
            banks.build(self.root, self.root, self.output, tool="python3")
        self.assertFalse(self.output.exists())

    @unittest.skipUnless(banks.TOOL.is_file(), "Requires the local bof3 codec")
    def test_real_codec_pack_and_noop(self):
        report = banks.build(self.root, self.sample, self.output, granular=True)
        self.assertEqual(report["counts"], {"changed": 1})
        combined = self.output / "banks.pk4"
        self.assertEqual(
            combined.read_bytes(), (self.output / "by-bank/etc_test.pk4").read_bytes()
        )
        with ZipFile(combined) as archive:
            (row,) = tomllib.loads(archive.read("assets/entries.toml").decode())[
                "entries"
            ]
            self.assertEqual(row["sha256"], banks.digest(BODY))
            self.assertEqual(row["entry"], 1)
            raw = archive.read(row["file"])
            self.assertEqual(raw[:64], FIRST)
            self.assertEqual(raw[1::16], BODY[1::16])
            self.assertEqual(
                banks.decode(banks.TOOL, self.root, raw[64:], (28, 84)),
                bytes((84 + 56) * 2),
            )
        self.assertEqual(self.path.read_bytes(), emi())
        source = banks.decode(banks.TOOL, self.root, LOOP, (28, 84))
        write_wav(self.sample, source[:168])
        result = banks.build(self.root, self.sample, self.root / "noop")
        self.assertIsNone(result["pack"])
        self.assertEqual(result["counts"], {"unchanged": 1})
