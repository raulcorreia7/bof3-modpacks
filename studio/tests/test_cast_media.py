"""Publish paired battle recordings and check the optional browser copies."""

import json
import shutil
import subprocess
import tempfile
import unittest
import wave
from pathlib import Path

from PIL import Image, features

from ..rendering import cast_media, clips, effects


def inferno(*, direct=True):
    row = {
        "id": 93,
        "ids": [93] if direct else [93, 195],
        "archive": "BIN/BMAGIC/MAGIC093.EMI",
        "loaded": 7233,
        "tick": 7426,
        "path": "images/093.png",
    }
    if direct:
        row["proof"] = "caster=0 selector=64 ability=93"
    return row


def metadata(row):
    ticks = clips.window(row)
    return {
        **{k: v for k, v in row.items() if k not in ("path", "ids")},
        "fps": clips.CLOCK / clips.PERIOD,
        "firstTick": ticks.start,
        "frames": len(ticks),
        "stride": ticks.step,
        "pcm": "same audio",
        "events": [{"image": "emi/bmagic/magic093/03", "vblank": row["loaded"]}],
    }


class PlaybackTests(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        self.source = self.root / "validation"
        self.output = self.root / "public"
        self.master = self.source / "clips/093.webm"
        self.master.parent.mkdir(parents=True)

    def test_lookahead_removes_reply_banner_on_the_sampling_grid(self):
        proof = metadata(inferno())
        self.assertEqual(cast_media.effect_frames(proof), 321)
        end = proof["firstTick"] + proof["frames"] * 2
        for magic, lead in (("120", 18), ("069", 12), ("118", 0)):
            for offset, expected in ((-2, 320), (-1, 321), (0, 321), (1, 321)):
                event = {
                    "image": f"emi/bmagic/magic{magic}/03",
                    "vblank": end + lead + offset,
                }
                changed = {**proof, "events": [*proof["events"], event]}
                self.assertEqual(cast_media.effect_frames(changed), expected)

    def test_reject_bad_timing_or_excluded_poster(self):
        proof = metadata(inferno())
        for patch in (
            {"stride": 0},
            {"frames": 0},
            {"tick": 7427},
            {"events": [{"image": "emi/bmagic/magic120/03", "vblank": 7444}]},
        ):
            with self.subTest(patch=patch), self.assertRaises(ValueError):
                cast_media.effect_frames({**proof, **patch})

    def fixture(self, *, direct=True):
        row = inferno(direct=direct)
        poster = self.source / "casts" / row["path"]
        poster.parent.mkdir(parents=True)
        Image.new("RGB", (320, 240), "green").save(poster)
        (self.source / "casts/index.json").write_text(json.dumps({"casts": [row]}))
        return row

    def recording(self, row, variant="original", **changes):
        path = (
            self.master
            if variant == "original"
            else self.master.parent / variant / self.master.name
        )
        path.parent.mkdir(exist_ok=True)
        path.write_bytes(variant.encode() + b" master")
        path.with_suffix(".png").write_bytes(variant.encode())
        data = {
            **metadata(row),
            "sha256": cast_media.digest(path),
            "image": cast_media.digest(path.with_suffix(".png")),
            **changes,
        }
        if "proof" in row:
            data["checksum"] = clips.fingerprint(data)
        path.with_suffix(".json").write_text(json.dumps(data))
        return path

    def publish(self):
        self.assertEqual(effects.publish_casts(self.output, self.source), 1)
        folder = self.output / "casts"
        index = (folder / "index.json").read_text()
        self.assertFalse((folder / "index.js").exists())
        self.assertEqual(
            index,
            json.dumps(json.loads(index), separators=(",", ":"), ensure_ascii=False)
            + "\n",
        )
        return json.loads(index)["casts"][0]

    def test_thumbnail_keeps_original_art_and_paths(self):
        row = self.fixture()
        original = self.source / "casts" / row["path"]
        published = self.publish()
        folder = self.output / "casts"
        self.assertEqual(published["path"], row["path"])
        self.assertEqual(
            (folder / published["path"]).read_bytes(), original.read_bytes()
        )
        if features.check("webp"):
            self.assertEqual(published["thumbnail"], "thumbs/093.webp")
            with Image.open(folder / published["thumbnail"]) as thumb:
                self.assertEqual(thumb.size, (96, 72))
                self.assertEqual(thumb.format, "WEBP")
        else:
            self.assertNotIn("thumbnail", published)

    def test_direct_publish_matches_both_posters_and_longer_window(self):
        row = self.fixture()
        for variant in ("original", "revamp"):
            self.recording(row, variant)
        published = self.publish()
        self.assertEqual(published["proof"], row["proof"])
        self.assertEqual(published["frames"], 321)
        self.assertEqual(published["effectFrames"], 321)
        self.assertEqual(published["clip"], "clips/093.webm")
        self.assertEqual(published["previews"], {})
        for variant in ("original", "revamp"):
            for kind, suffix in (("posters", b""), ("variants", b" master")):
                path = self.output / "casts" / published[kind][variant]
                self.assertEqual(path.read_bytes(), variant.encode() + suffix)
        self.assertNotIn("checksum", published)
        self.assertNotIn("events", published)

    def test_older_group_with_only_an_original_has_no_invented_variant(self):
        row = self.fixture(direct=False)
        self.recording(row)
        published = self.publish()
        self.assertEqual(published["ids"], row["ids"])
        self.assertNotIn("proof", published)
        self.assertEqual(published["variants"], {"original": "clips/093.webm"})
        self.assertEqual(published["frames"], 270)
        self.assertEqual(published["effectFrames"], 270)

    def test_divergent_replays_cannot_publish_an_index(self):
        row = self.fixture()
        self.recording(row)
        for changes in (
            {"tick": 7428},
            {"proof": "caster=1 selector=64 ability=93"},
            {"events": []},
            {"pcm": "different audio"},
            {"frames": 320},
        ):
            self.recording(row, "revamp", **changes)
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                self.publish()
            self.assertFalse((self.output / "casts/index.json").exists())

    def test_tampering_with_master_poster_or_metadata_blocks_publication(self):
        row = self.fixture()
        for suffix in (".webm", ".png", ".json"):
            path = self.recording(row).with_suffix(suffix)
            if suffix == ".json":
                data = json.loads(path.read_text())
                data["pcm"] = "changed"
                path.write_text(json.dumps(data))
            else:
                path.write_bytes(b"altered")
            with self.subTest(suffix=suffix), self.assertRaises(ValueError):
                self.publish()
            self.assertFalse((self.output / "casts/index.json").exists())
            self.assertFalse((self.output / "casts/index.js").exists())

    def test_direct_master_requires_intact_metadata_before_encoding(self):
        path = self.recording(self.fixture()).with_suffix(".json")
        proof = json.loads(path.read_text())
        for data in (
            {**proof, "fps": 30},
            {k: v for k, v in proof.items() if k != "checksum"},
        ):
            path.write_text(json.dumps(data))
            with self.assertRaisesRegex(ValueError, "metadata"):
                cast_media.make_preview(self.master)

    def test_preview_publication_checks_rate_and_malformed_cache(self):
        row = self.fixture()
        master = self.recording(row)
        proof = json.loads(master.with_suffix(".json").read_text())
        compact = master.with_suffix(".mp4")
        compact.write_bytes(b"playback")
        cache = master.with_suffix(".mp4.json")
        cache.write_text(
            json.dumps(
                {
                    "frames": proof["frames"],
                    "fps": proof["fps"],
                    "sha256": cast_media.digest(compact),
                    "source": proof["sha256"],
                }
            )
        )
        self.assertEqual(self.publish()["previews"], {"original": "clips/093.mp4"})
        self.assertIsNone(cast_media.preview_record(master, {**proof, "fps": 30}))
        cache.write_bytes(b"\xff")
        self.assertEqual(self.publish()["previews"], {})

    @unittest.skipUnless(
        shutil.which("ffmpeg") and shutil.which("ffprobe"), "requires FFmpeg"
    )
    def test_real_preview_trim_cache_and_repair(self):
        ticks = range(2, 26, 2)
        for tick in ticks:
            Image.new("RGB", (32, 24), (tick * 8, 50, 100)).save(
                self.root / f"shot-{tick}.png"
            )
        with wave.open(str(self.root / "track.wav"), "wb") as track:
            track.setparams((2, 2, 44100, 0, "NONE", "NONE"))
            track.writeframes(bytes(4 * clips.samples(ticks.stop)))
        clips.encode(self.root, ticks).replace(self.master)
        mp4 = self.master.with_suffix(".mp4")
        proof = {
            "sha256": cast_media.digest(self.master),
            "frames": len(ticks),
            "stride": 2,
            "firstTick": ticks.start,
            "tick": 8,
            "loaded": 4,
            "fps": clips.CLOCK / clips.PERIOD,
            "events": [],
        }

        def encode():
            data = {**proof, "checksum": clips.fingerprint(proof)}
            self.master.with_suffix(".json").write_text(json.dumps(data))
            return cast_media.make_preview(self.master)

        self.assertTrue(encode())
        self.assertFalse(encode())
        proof["events"] = [{"image": "emi/bmagic/magic118/03", "vblank": 18}]
        self.assertIsNone(cast_media.preview_record(self.master, proof))
        self.assertTrue(encode())
        streams = json.loads(
            subprocess.check_output(
                [
                    "ffprobe",
                    "-v",
                    "error",
                    "-count_frames",
                    "-show_streams",
                    "-of",
                    "json",
                    mp4,
                ],
                timeout=10,
            )
        )["streams"]
        video, audio = streams
        self.assertEqual(
            (video["codec_name"], video["nb_read_frames"], video["color_space"]),
            ("h264", "8", "bt709"),
        )
        self.assertEqual((audio["codec_name"], audio["channels"]), ("aac", 2))
        self.assertAlmostEqual(float(audio["duration"]), 8 / proof["fps"], delta=0.04)
        mp4.write_bytes(b"corrupt")
        self.assertIsNone(cast_media.preview_record(self.master, proof))
        self.assertTrue(encode())
        self.master.write_bytes(b"tampered")
        with self.assertRaisesRegex(ValueError, "master"):
            encode()
