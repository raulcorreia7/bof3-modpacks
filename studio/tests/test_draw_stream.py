"""Private live layers preserve PSX submission order, coverage and exact SPU time."""

import base64
import hashlib
import os
import shutil
import struct
import subprocess
import tempfile
import unittest
import wave
from pathlib import Path
from types import SimpleNamespace

import numpy as np
from PIL import Image

from studio import paths
from studio.rendering import clips
from studio.rendering import draw_stream as stream
from studio.tests.test_spell_draws import capture


def triangle(tick, flags, vertices, *, semi=True, key=0, clip=(0, 0, 320, 240)):
    return stream.HEADER.pack(
        tick, flags, 32384, semi, 64, 48, 2, 1, *clip, key, 65535
    ) + b"".join(stream.VERTEX.pack(*p) for p in vertices)


def rows(data):
    return np.frombuffer(data, "<u2").reshape(-1, stream.WORDS)


class DrawStreamTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.output = self.root / "draw-stream"
        (self.output / "textures").mkdir(parents=True)
        self.folder = self.root / "scratch"
        (self.folder / "dump").mkdir(parents=True)
        self.raw = bytes.fromhex("000000ff 00ff0000")
        self.key = capture(self.folder / "dump", self.raw)["id"]
        self.hash = int(self.key.split("-")[1], 16)
        self.flat = stream.FLAT | stream.POLYGON
        self.points = [
            (-1, 0, 63, 48, 128, 128, 128),
            (1, 0, 65, 48, 1, 2, 3),
            (-1, 1, 63, 49, 255, 254, 253),
        ]
        self.textures = stream.Textures(
            self.root,
            self.output,
            self.folder,
            {},
            {self.key: {"slots": [4], "paletteSlot": 5}},
        )

    def test_exact_key_stp_and_mirrored_sprite(self):
        flags = 29 | stream.SPRITE | stream.FLIP_U | 0x20 | 0x80
        record = triangle(9, flags, self.points, key=self.hash, clip=(1, 2, 3, 4))
        draw, skipped = stream.draw_packet(rows(record + record), self.textures)
        self.assertEqual(skipped, 0)
        self.assertEqual(draw["indices"], [0, 1, 2, 0, 1, 2])
        self.assertEqual(draw["vertices"][1], (1, 0, 2, 0, 1, 2, 3))
        self.assertEqual(draw["vertices"][2], (-1, 1, 0, 1, 255, 254, 253))
        self.assertEqual(draw["clip"], [1, 2, 4, 6])
        self.assertEqual((draw["layer"], draw["mode"]), ("effect", 2))
        texture = self.textures.entries[draw["texture"]]
        self.assertEqual(texture["key"], self.key)
        self.assertEqual(texture["origin"], [64, 48])
        self.assertEqual(texture["page"], [832, 256])
        self.assertEqual(texture["clut"], 32384)
        self.assertEqual(texture["bpp"], 1)
        self.assertEqual(texture["slots"], [4])
        self.assertEqual(texture["paletteSlot"], 5)
        self.assertEqual(texture["stamp"], hashlib.sha256(self.raw).hexdigest())
        self.assertEqual(base64.urlsafe_b64decode(texture["stp"]), bytes([1]))
        with Image.open(self.root / texture["source"]) as image:
            self.assertEqual(image.tobytes(), bytes.fromhex("000000ff 00ff00ff"))

    def test_transient_pages_use_local_pixels_and_keep_the_original_stp(self):
        # The same bytes can also occur in an authored pack. Transient reads
        # must preserve the sampled image even when an edition replaces it.
        self.textures.catalog[self.key] = {
            "pack": "faithful-spells-01",
            "source_sha256": "stale",
        }
        (self.folder / f"{self.key}.bin").write_bytes(self.raw)
        dynamic = rows(
            triangle(9, 29 | stream.POLYGON, self.points, key=self.hash, semi=2)
        )
        draw, skipped = stream.draw_packet(dynamic, self.textures)
        self.assertEqual((skipped, draw["mode"]), (0, 0))
        self.textures.pages.bind([[draw]], self.textures.publish_page)
        sheet = self.textures.entries[draw["texture"]]
        self.assertEqual(
            sheet["samples"], [{"key": self.key, "origin": [64, 48], "offset": [1, 1]}]
        )
        self.assertEqual(sheet["pack"], "")
        self.assertEqual(sheet["slots"], [])
        self.assertEqual(draw["vertices"][0], (-1, 0, 0, 1, 128, 128, 128))
        self.assertEqual((sheet["width"], sheet["height"]), (4, 3))
        self.assertEqual(base64.urlsafe_b64decode(sheet["stp"]), bytes.fromhex("3303"))
        with Image.open(self.root / sheet["source"]) as image:
            self.assertEqual(
                image.tobytes(),
                bytes.fromhex("000000ff 000000ff 00ff00ff 00ff00ff") * 3,
            )

    def test_corrupt_vram_sample_does_not_fall_back_to_an_ordinary_dump(self):
        (self.folder / f"{self.key}.bin").write_bytes(self.raw[::-1])
        with self.assertRaisesRegex(ValueError, "GPU sample mismatch"):
            stream.draw_packet(
                rows(triangle(9, 29, self.points, key=self.hash, semi=3)), self.textures
            )

    def test_sheet_aliases_include_alpha_and_only_identical_subregions(self):
        from ..rendering.sampled_pages import Sample, pack

        data = np.arange(20, dtype="<u4").reshape(4, 5)
        inside = data[1:3, 2:4]
        tiles = {
            -1: Sample("large", 7, 8, data),
            -2: Sample("small", 9, 9, inside),
            -3: Sample("small", 11, 12, inside),
            -4: Sample("blend", 9, 9, inside ^ 0xFF000000),
        }
        ((sheet, offsets),) = pack(tiles)
        locations = {i: (x, y) for i, x, y in offsets}
        self.assertEqual(locations[-2], (3, 2))
        self.assertEqual(locations[-2], locations[-3])
        self.assertNotEqual(locations[-2], locations[-4])
        for i, (x, y) in locations.items():
            sample = tiles[i]
            np.testing.assert_array_equal(
                sheet.pixels[y : y + sample.height, x : x + sample.width], sample.pixels
            )

    def test_sheet_shelves_never_overflow_or_lose_the_last_row(self):
        from ..rendering.sampled_pages import Sample, pack

        tiles = {
            -i: Sample(str(i), 0, 0, np.full((256, 256), i, dtype="<u4"))
            for i in range(1, 8)
        }
        seen = set()
        for sheet, offsets in pack(tiles):
            self.assertLessEqual(sheet.pixels.shape[0], 512)
            self.assertLessEqual(sheet.pixels.shape[1], 1024)
            for i, x, y in offsets:
                self.assertEqual(sheet.pixels[y + 255, x + 255], -i)
                self.assertNotIn(i, seen)
                seen.add(i)
        self.assertEqual(seen, set(tiles))

    def test_texture_stamp_must_match_installed_original(self):
        self.textures.catalog[self.key] = {
            "pack": "faithful-spells-01",
            "source_sha256": "bad",
        }
        with self.assertRaisesRegex(ValueError, "Source mismatch"):
            stream.draw_packet(
                rows(triangle(9, 29, self.points, key=self.hash)), self.textures
            )

    def test_scaled_tile_seam_uses_the_second_uv_pair(self):
        flags = stream.POLYGON | stream.TILE_SEAM
        point = (10, 23, -32760, 0x3015, 1, 2, 3)
        vertices, _ = stream.geometry(
            rows(triangle(1, flags, [point] * 3)), flags, 64, 48
        )
        self.assertEqual(vertices, [(10, 23, 64, 0, 1, 2, 3)])

    def test_entire_mirrored_sprite_in_next_page_repeat(self):
        flags = stream.SPRITE | stream.FLIP_U | 29
        vertices = [
            (70, 133, 263, 0, 128, 128, 128),
            (78, 133, 255, 0, 128, 128, 128),
            (70, 165, 263, 32, 128, 128, 128),
        ]
        data = rows(triangle(9, flags, vertices, key=self.hash)).copy()
        data[0, 4:8] = (0, 0, 256, 33)
        draw, skipped = stream.draw_packet(data, SimpleNamespace(add=lambda _: 0))
        self.assertEqual(skipped, 0)
        self.assertEqual([v[2:4] for v in draw["vertices"]], [(8, 0), (0, 0), (8, 32)])

    def test_draw_order_and_display_hold_across_vblanks(self):
        path = self.folder / "triangles.bin"
        path.write_bytes(
            b"".join(
                triangle(tick, self.flat | (mode << 5), self.points)
                for tick, mode in [(9, 1), (9, 0), (9, 1), (13, 3)]
            )
        )
        frames, omitted = stream.timeline(path, range(10, 16, 2), self.textures)
        self.assertEqual(omitted, 0)
        self.assertEqual(
            [[d["mode"] for d in fr] for fr in frames], [[2, 1, 2], [2, 1, 2], [4]]
        )
        self.assertTrue(all(d["texture"] is None for fr in frames for d in fr))
        path.write_bytes(path.read_bytes()[:-1])
        with self.assertRaisesRegex(ValueError, "incomplete"):
            stream.timeline(path, range(10, 16, 2), self.textures)

    def test_uneditable_framebuffer_is_reported_without_claiming_a_key(self):
        record = triangle(9, 29 | 0x100, self.points)
        self.assertEqual(stream.draw_packet(rows(record), self.textures), (None, 1))
        self.assertEqual(self.textures.entries, [])

    def test_particle_packets_are_native_one_pixel_rectangles(self):
        corners = [(3, 4), (4, 4), (4, 5), (3, 5)]
        vertices = [(x, y, 0, 0, 90, 15, 180) for x, y in corners]
        first = triangle(9, self.flat | 15, vertices[:3])
        second = triangle(9, self.flat | 15, [vertices[i] for i in [0, 2, 3]])
        draw, skipped = stream.draw_packet(rows(first + second), self.textures)
        self.assertEqual(skipped, 0)
        self.assertEqual(
            base64.urlsafe_b64decode(draw["points"]),
            struct.pack("<HHBBB", 3, 4, 90, 15, 180),
        )
        self.assertEqual(draw["vertices"], [])
        self.assertEqual(draw["indices"], [])
        self.assertEqual(
            stream.draw_packet(rows(first + first), self.textures), (None, 0)
        )

    def test_short_streaks_preserve_order_and_mixed_geometry(self):
        def rectangle(x, y, w, h):
            points = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)]
            vertices = [(s, t, 0, 0, 255, 255, 255) for s, t in points]
            return triangle(1, self.flat, vertices[:3]) + triangle(
                1, self.flat, [vertices[i] for i in [0, 2, 3]]
            )

        plots = rectangle(-1, 0, 2, 1) + rectangle(4, 5, 1, 2)
        packed = stream.particle_points(rows(plots))
        self.assertNotIn("/", packed)
        self.assertNotIn("+", packed)
        self.assertEqual(
            list(struct.iter_unpack("<HHBBB", base64.urlsafe_b64decode(packed))),
            [(0, 0, 255, 255, 255), (4, 5, 255, 255, 255), (4, 6, 255, 255, 255)],
        )
        self.assertIsNone(stream.particle_points(rows(plots + rectangle(0, 0, 2, 2))))

    @unittest.skipUnless(shutil.which("flac"), "requires FLAC encoder")
    def test_lossless_audio_alignment(self):
        wav = self.folder / "audio.wav"
        out = self.output / "093.flac"
        ticks = range(2, 12, 2)
        samples = np.arange(clips.samples(16) * 2, dtype="<i2").reshape(-1, 2)
        with wave.open(str(wav), "wb") as file:
            file.setparams((2, 2, 44100, 0, "NONE", ""))
            file.writeframes(samples.tobytes())
        stamp = stream.audio_track(wav, out, ticks, 16)
        raw = subprocess.check_output(
            [
                "flac",
                "--silent",
                "--decode",
                "--stdout",
                "--force-raw-format",
                "--endian=little",
                "--sign=signed",
                out,
            ]
        )
        self.assertEqual(raw, samples[clips.samples(2) : clips.samples(12)].tobytes())
        self.assertEqual(stamp, hashlib.sha256(raw).hexdigest())
        with self.assertRaisesRegex(ValueError, "SPU"):
            stream.audio_track(wav, out, ticks, 17)

    @unittest.skipUnless(
        os.getenv("DRAW_BUILD") and os.getenv("BOF3_DISC"),
        "requires Enhanced CMake build, USA disc, Studio project and direct cast evidence",
    )
    def test_inferno_from_replayed_gpu_packets(self):
        root = paths.studio_root()
        args = SimpleNamespace(
            root=root,
            output=self.root / "result",
            casts=Path(
                os.getenv("DRAW_CASTS", "build/validation/direct-casts/casts")
            ).resolve(),
            draws=root / "work/spell-draws",
            disc=paths.disc(),
            jobs=1,
            ids=[93],
            build=Path(os.environ["DRAW_BUILD"]).resolve(),
            no_audio=False,
        )
        stream.build(args)
        actual = stream.spell_draws.read(args.output / "093.json")
        (entry,) = stream.spell_draws.read(args.output / "index.json")["casts"]
        self.assertEqual(len(entry["keys"]), 3)
        self.assertIn("130x192-55d8abc747d883f6", entry["keys"])
        self.assertEqual(len(actual["frames"]), 321)
        self.assertEqual(
            actual["firstTick"] + actual["poster"] * actual["stride"], 7426
        )
        self.assertFalse(actual["partial"])
        selected = actual["frames"][actual["poster"]]
        self.assertTrue(any(d["layer"] == "effect" for d in selected))
        self.assertTrue((args.output / "093.flac").is_file())
