"""Cast recording checks with synthetic frames, audio and disposable cache files."""

import hashlib
import io
import json
import shutil
import subprocess
import tempfile
import unittest
import wave
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

from PIL import Image

from ..rendering import clips, fields, story

INFERNO = {
    "id": 93,
    "archive": "BIN/BMAGIC/MAGIC093.EMI",
    "loaded": 7233,
    "tick": 7426,
    "path": "images/093.png",
}
EVENTS = [
    {"image": "emi/boss/boss001/13", "vblank": 6879},
    {"image": "emi/bmagic/magic093/03", "vblank": 7233},
]


class ClipTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)

    def test_ntsc_trim_uses_short_first_vblank_and_integer_remainder(self):
        # GPU clock 53,693,175 Hz. The first field takes 240 lines, later ones 263.
        self.assertEqual([clips.samples(i) for i in range(4)], [0, 672, 1410, 2147])
        self.assertEqual(clips.samples(7172), 5287453)
        self.assertEqual(clips.samples(7712), 5685565)
        with self.assertRaises(ValueError):
            clips.samples(-1)

    def test_window_keeps_reviewed_frame_for_either_tick_parity(self):
        self.assertEqual(clips.window(INFERNO), range(7172, 7712, 2))
        odd = clips.window({**INFERNO, "tick": 7427})
        self.assertEqual(odd, range(7173, 7713, 2))
        self.assertEqual(odd.index(7427), 127)
        for changes in ({"tick": 7712}, {"loaded": 60, "tick": 16}):
            with self.assertRaisesRegex(ValueError, "No reviewed frame"):
                clips.window({**INFERNO, **changes})

    def report(self, log="mods   cast enabled", **changes):
        ticks = clips.window(INFERNO)
        report = {
            "images": EVENTS,
            "reason": "frames reached",
            "vblanks": ticks.stop + 2,
            "status": 0,
            "counts": {"no_native": 0, "low_read_sites": 0},
            "artifacts": {"shots": [{"vblank": tick} for tick in ticks]},
        }
        (self.root / "report.json").write_text(json.dumps({**report, **changes}))
        (self.root / "log.txt").write_text(log)
        return ticks

    def test_direct_capture_verifies_action_and_records_lookahead_only_in_log(self):
        row = {**INFERNO, "proof": "caster=0 selector=64 ability=93"}
        ticks = clips.window(row)
        end = clips.report_end(row, ticks)
        self.assertEqual(end, ticks.stop + 20)
        log = "mods   cast enabled\npack=cast " + row["proof"]
        report_ticks = self.report(log, vblanks=end)
        with self.assertRaisesRegex(ValueError, "Unverified action"):
            clips.validate(
                self.root, {**row, "proof": "caster=0 selector=3 ability=93"}, ticks, []
            )
        start = clips.samples(ticks.start)
        stop = clips.samples(ticks.stop)
        self.audio(start, stop, clips.samples(end))
        if ticks != report_ticks:
            path = self.root / "report.json"
            report = json.loads(path.read_text())
            report["artifacts"]["shots"] = [{"vblank": t} for t in ticks]
            path.write_text(json.dumps(report))
        proof = clips.validate(self.root, row, ticks, [])
        self.assertEqual(
            proof["pcm"], hashlib.sha256(bytes(4 * (stop - start))).hexdigest()
        )

    def audio(self, start, stop, total, rate=44100):
        """Silence inside the trim, full scale immediately before and after."""
        path = self.root / "track.wav"
        with wave.open(str(path), "wb") as track:
            track.setparams((2, 2, rate, total, "NONE", "NONE"))
            track.writeframesraw(b"\xff\x7f" * (2 * start))
            track.writeframesraw(bytes(4 * (stop - start)))
            track.writeframesraw(b"\x00\x80" * (2 * (total - stop)))
        return path

    def test_replay_rejects_bad_trace_shot_order_and_pack_leaks(self):
        for changed in (
            {"status": 1},
            {"vblanks": 7713},
            {"counts": {"no_native": 1, "low_read_sites": 0}},
            {"counts": {"no_native": 0, "low_read_sites": 1}},
            {"images": [EVENTS[0], {**EVENTS[1], "vblank": 7234}]},
            {
                "artifacts": {
                    "shots": [{"vblank": t} for t in reversed(clips.window(INFERNO))]
                }
            },
            {"log": "mods   cast enabled\nERROR input route failed at line 5"},
            {"log": "mods   cast enabled\nmods   extra enabled"},
            {"log": "mods   cast enabled\nUsing replacement texture"},
        ):
            ticks = self.report(**changed)
            with self.assertRaisesRegex(ValueError, "Unverified replay"):
                clips.validate(self.root, INFERNO, ticks, [])
        ticks = self.report("mods   cast enabled\nmods   revamp enabled")
        with self.assertRaisesRegex(ValueError, "Unverified replay"):
            clips.validate(self.root, INFERNO, ticks, [Path("revamp.pk4")])

    def test_pcm_digest_excludes_preroll_and_tail_and_rejects_short_reads(self):
        ticks = self.report()
        path = self.audio(5287453, 5685565, 5687039)
        expected = hashlib.sha256(bytes(398112 * 4)).hexdigest()
        self.assertEqual(
            clips.validate(self.root, INFERNO, ticks, []),
            {"events": EVENTS, "pcm": expected},
        )
        self.report(
            "mods   cast enabled\nmods   revamp enabled\nUsing replacement texture"
        )
        proof = clips.validate(self.root, INFERNO, ticks, [Path("revamp.pk4")])
        self.assertEqual(proof["pcm"], expected)
        self.report()
        # Keep the header and the entire requested trim intact. Lose only tail bytes.
        with path.open("r+b") as handle:
            handle.truncate(path.stat().st_size - 1)
        with self.assertRaisesRegex(ValueError, "Incomplete SPU"):
            clips.validate(self.root, INFERNO, ticks, [])
        self.audio(0, 16, 16, rate=48000)
        with self.assertRaisesRegex(ValueError, "format"):
            clips.validate(self.root, INFERNO, ticks, [])

    @unittest.skipUnless(
        shutil.which("ffmpeg") and shutil.which("ffprobe"),
        "requires FFmpeg and ffprobe",
    )
    def test_encoded_frame_colors_order_and_audio_trim(self):
        ticks = range(6, 14, 2)
        self.audio(4358, 10256, 11731)
        pixels = bytearray()
        for tick in ticks:
            image = Image.new("RGB", (32, 24), (tick * 17, 211, 37))
            image.putpixel((tick, 7), (0, 12, 255))
            image.save(self.root / f"shot-{tick}.png")
            pixels.extend(image.tobytes())
        target = clips.encode(self.root, ticks)
        command = ["ffmpeg", "-v", "error", "-threads", "1", "-i", target]
        video = subprocess.check_output(
            [*command, "-map", "0:v", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"],
            timeout=15,
        )
        audio = subprocess.check_output(
            [*command, "-map", "0:a", "-ar", "44100", "-f", "s16le", "-"],
            timeout=15,
        )
        self.assertEqual(video, bytes(pixels))
        self.assertAlmostEqual(len(audio) / 4, 5898, delta=1)
        self.assertFalse(any(audio))

    def test_module_override_and_multi_track_changes_reach_all_signatures(self):
        app = self.root / "game"
        app.write_bytes(b"engine")
        disc = self.root / "disc.cue"
        disc.write_text('FILE "one/track.bin" BINARY\nFILE "two/track.bin" BINARY\n')
        route = self.root / "route.txt"
        route.write_text("test")
        for folder in ("one", "two"):
            (self.root / folder).mkdir()
            (self.root / folder / "track.bin").write_bytes(folder.encode())
        (self.root / "game.so").write_bytes(b"ignored")
        module = self.root / "override.so"
        module.write_bytes(b"active")
        args = SimpleNamespace(binary=app, disc=disc, input=route, seed=self.root)
        with patch.dict("os.environ", GAME_MODULE_PATH=str(module)):
            current = fields.engine_inputs(app, disc)
            self.assertNotIn("game.so", current)
            self.assertEqual(current["override.so"], fields.digest(module))
            self.assertEqual(
                story.inputs(app, disc, route), fields.inputs(args)["files"]
            )
            for component in ("one/track.bin", "two/track.bin", "override.so"):
                (self.root / component).write_bytes(b"changed")
                updated = fields.engine_inputs(app, disc)
                self.assertNotEqual(updated, current, component)
                current = updated

    def test_cache_reuses_only_verified_inputs_and_outputs(self):
        fixture = self.root / "casts"
        (fixture / "images").mkdir(parents=True)
        route = fixture / "route.txt"
        route.write_text("step")
        still = fixture / INFERNO["path"]
        image = Image.new("RGB", (320, 240), "blue")
        image.save(still)
        args = SimpleNamespace(
            validation=self.root,
            work=fixture,
            output=self.root / "clips",
            binary=self.root / "app",
            disc=self.root / "disc",
            packs={"original": {}},
            signatures={"original": ["engine", "settings"]},
        )

        def encode(folder, ticks):
            image.save(folder / f"{ticks.index(INFERNO['tick']):04}.png")
            encoded = folder / "clip.webm"
            encoded.write_bytes(b"video")
            return encoded

        def record():
            return clips.render(args, INFERNO, "original")

        with (
            patch.object(
                clips.subprocess, "run", return_value=SimpleNamespace(returncode=0)
            ) as run,
            patch.object(
                clips.subprocess, "check_output", return_value=image.tobytes()
            ) as decode,
            patch.object(
                clips, "validate", return_value={"events": EVENTS, "pcm": "recording"}
            ),
            patch.object(clips, "encode", side_effect=encode),
        ):
            first = record()
            self.assertEqual(record(), first)
            self.assertEqual(run.call_count, 1)
            for i, (suffix, payload) in enumerate(
                (
                    ("webm", b"damaged"),
                    ("png", b"damaged"),
                    ("json", b"not-json"),
                    ("json", b"null"),
                    ("json", json.dumps({**first, "fps": 5}).encode()),
                ),
                start=2,
            ):
                (args.output / ("093." + suffix)).write_bytes(payload)
                self.assertEqual(record(), first)
                self.assertEqual(run.call_count, i)
            route.write_text("new route")
            self.assertNotEqual(record()["inputs"], first["inputs"])
            Image.new("RGB", (320, 240), "red").save(still)
            with self.assertRaisesRegex(ValueError, "verified still"):
                record()
            image.save(still)
            args.signatures["original"][0] = "new engine"
            decode.return_value = bytes(320 * 240 * 3)
            with self.assertRaisesRegex(ValueError, "renderer colors"):
                record()

    def test_compare_rejects_audio_or_event_divergence(self):
        reference = {"events": EVENTS, "pcm": "audio"}
        args = SimpleNamespace(original_only=False)
        for changed in ({"events": []}, {"pcm": "other"}):
            with (
                patch.object(
                    clips, "render", side_effect=[reference, {**reference, **changed}]
                ),
                self.assertRaisesRegex(ValueError, "divergence"),
            ):
                clips.compare(args, INFERNO)
        args.original_only = True
        with patch.object(clips, "render", return_value=reference) as render:
            clips.compare(args, INFERNO)
            render.assert_called_once_with(args, INFERNO, "original")

    def test_cli_rejects_alias_ids_and_surfaces_failed_jobs(self):
        data = {"casts": [{**INFERNO, "ids": [93, 195]}]}
        index = self.root / "casts/index.json"
        index.parent.mkdir()
        index.write_text(json.dumps(data))
        app = self.root / "game"
        disc = self.root / "disc.iso"
        app.write_bytes(b"engine")
        disc.write_bytes(b"disc")
        command = [
            "studio clips",
            "--binary",
            str(app),
            "--disc",
            str(disc),
            "--validation",
            str(self.root),
            "--original-only",
            "--ids",
        ]
        errors = io.StringIO()
        with (
            patch("sys.argv", [*command, "195"]),
            redirect_stderr(errors),
            self.assertRaises(SystemExit) as stop,
        ):
            clips.main()
        self.assertEqual(stop.exception.code, 2)
        self.assertIn("primary ability IDs", errors.getvalue())
        with (
            patch("sys.argv", [*command, "93"]),
            patch.object(
                clips, "compare", side_effect=ValueError("broken replay")
            ) as job,
            redirect_stdout(io.StringIO()),
            self.assertRaisesRegex(SystemExit, "Unverified casts"),
        ):
            clips.main()
        args, row = job.call_args.args
        self.assertEqual(args.packs, {"original": {}})
        self.assertEqual(row["id"], 93)
