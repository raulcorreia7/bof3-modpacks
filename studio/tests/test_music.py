"""Small synthetic Sony SEP package with running status and four occupied slots."""

import json
import struct
import tempfile
import tomllib
import unittest
from pathlib import Path
from unittest.mock import patch
from zipfile import ZipFile

from ..media import music

EVENTS = bytes.fromhex("00 90 40 7f 81 01 40 00 00 ff 2f 00")
SEP = b"pQES\x00\x00" + b"".join(
    struct.pack(">HH3sBBI", i, 48, b"\x07\xa1\x20", 4, 2, len(EVENTS)) + EVENTS
    for i in range(4)
)


class Music(unittest.TestCase):
    def test_refresh_is_repeatable_and_preserves_a_rehearsal_and_changed_metadata(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        output = root / "music"
        output.mkdir()
        (output / "rehearsal.mid").write_bytes(b"own score")
        rows = [{"id": "cue", "title": "Original"}]
        with patch.object(music, "catalog", return_value=rows):
            with self.assertRaises(FileExistsError):
                music.build(root, output)
            with self.assertRaises(ValueError):
                music.build(root, root / "unmanaged", index_only=True)
            for _ in range(2):
                music.build(root, output, index_only=True)
                self.assertEqual(
                    json.loads((output / "tracks.json").read_bytes()), rows
                )
            (output / "tracks.json").write_text('[{"id":"local"}]')
            with self.assertRaisesRegex(FileExistsError, "Preserving"):
                music.build(root, output, index_only=True)
        self.assertEqual((output / "rehearsal.mid").read_bytes(), b"own score")
        self.assertEqual(
            json.loads((output / "tracks.json").read_bytes()), [{"id": "local"}]
        )

    def test_running_status_and_midi(self):
        slots = music.sequences(SEP)
        self.assertEqual(len(slots), 4)
        self.assertEqual(slots[0][:2], (19, len(EVENTS)))
        self.assertEqual(slots[3][0], 19 + 3 * (13 + len(EVENTS)))
        mid = slots[0][2]
        self.assertEqual(mid[:4], b"MThd")
        self.assertEqual(mid[12:14], b"\x000")
        self.assertEqual(len(mid) - 22, struct.unpack_from(">I", mid, 18)[0])
        self.assertEqual(mid[26:29], (500000).to_bytes(3, "big"))
        self.assertTrue(
            mid.endswith(
                bytes.fromhex("00 90 40 7f 81 01 90 40 00 00 ff 2f 00 00 ff 2f 00")
            )
        )

    def test_malformed_package_and_event(self):
        for bad in (
            SEP[1:],
            SEP[:8],
            SEP[:-1],
            SEP + b"\x00",
            SEP[:6] + b"\x01" + SEP[7:],
        ):
            with self.assertRaises(ValueError):
                music.sequences(bad)
        for event in (
            b"\x00",
            b"\x00\x01",
            b"\x00\x90\x12",
            b"\x80" * 5,
            b"\x00\xff\x51\x03",
        ):
            with self.assertRaises(ValueError):
                music.expand(event)

    def test_exact_tempo_change_only(self):
        edited = music.tempo_package(SEP, 3, 600000)
        pos = music.sequences(SEP)[3][0] - 9
        self.assertEqual(
            edited, SEP[:pos] + (600000).to_bytes(3, "big") + SEP[pos + 3 :]
        )
        old = music.sequences(SEP)[3][2]
        new = music.sequences(edited)[3][2]
        self.assertEqual(music.midi_tempo(old, new), 600000)
        browser = bytearray(new[:-4])
        struct.pack_into(">I", browser, 18, len(browser) - 22)
        self.assertEqual(music.midi_tempo(old, browser), 600000)
        browser[-6] ^= 1
        with self.assertRaises(ValueError):
            music.midi_tempo(old, browser)
        for invalid in (0, 249999, 500000, 1500001):
            with self.assertRaises(ValueError):
                music.tempo_package(SEP, 0, invalid)

    def test_asset_pack_is_exact_and_exclusive(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            f = root / "work/t1-extracted/catalog/audio-sequence/BIN/BGM/FOO/1.seq"
            f.parent.mkdir(parents=True)
            f.write_bytes(SEP)
            row = {
                "source": "BIN/BGM/FOO.EMI",
                "entry": 1,
                "sha256": music.banks.digest(SEP),
                "slot": 1,
            }
            out = root / "score.pk4"
            music.pack(root, row, out, bpm=100)
            with ZipFile(out) as z:
                [entry] = tomllib.loads(z.read("assets/entries.toml").decode())[
                    "entries"
                ]
                self.assertEqual(entry["archive"], row["source"])
                self.assertEqual(entry["sha256"], row["sha256"])
                self.assertEqual(entry["entry"], 1)
                self.assertEqual(
                    z.read(entry["file"]), music.tempo_package(SEP, 1, 600000)
                )
            with self.assertRaises(ValueError):
                music.pack(root, row, out, bpm=115)
            self.assertEqual(f.read_bytes(), SEP)
            f.write_bytes(SEP[:-1])
            with self.assertRaises(ValueError):
                music.pack(root, row, root / "bad.pk4", bpm=115)
            self.assertFalse((root / "bad.pk4").exists())

    def test_alias_uses_its_disc_bank(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            base = root / "work/t1-extracted"
            source = "BIN/ETC/TEST.EMI"
            path = base / "disc" / source
            path.parent.mkdir(parents=True)
            image = bytearray(10240)
            struct.pack_into("<I4x8s", image, 0, 4, b"MATH_TBL")
            for i, (size, selector, kind) in enumerate(
                [(32, 2, 6), (len(SEP), 3, 10), (32, 3, 6), (32, 3, 7)]
            ):
                struct.pack_into("<II4xH", image, (i + 1) * 16, size, selector, kind)
            image[4096 : 4096 + len(SEP)] = SEP
            path.write_bytes(image)
            seq = base / "catalog/audio-sequence/BIN/ETC/TEST/1.seq"
            seq.parent.mkdir(parents=True)
            seq.write_bytes(SEP)
            opts = ["etc_test_slot0", "etc_test_slot2"]
            with patch.object(
                music.banks,
                "load_bank",
                return_value=music.banks.Bank(opts[1], source, 3, b"", ()),
            ):
                row, _, _ = music.resolve(root, source, opts)
                self.assertEqual(row["bank"], opts[1])
                self.assertEqual(row["body"], 3)
                seq.write_bytes(SEP[:-1])
                with self.assertRaises(ValueError):
                    music.resolve(root, source, opts)
