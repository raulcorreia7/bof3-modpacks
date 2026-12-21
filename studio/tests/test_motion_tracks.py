"""Presentation-only animation samples and optional Enhanced replay proof."""

import csv
import os
import shutil
import struct
import subprocess
import tempfile
import unittest
import zipfile
from io import BytesIO
from pathlib import Path
from types import SimpleNamespace

from pack_writer import write_pack

from ..actors import motion_tracks
from ..rendering import toggles


def fixture():
    # Two four-tick steps followed by a branch back to step zero.
    header = struct.pack("<4I", 16, 20, 24, 40)
    script = bytes([2, 3, 4, 0, 4, 1, 128, 0])
    source = SimpleNamespace(
        hero={"animations": [{"animation": 0, "steps": [0, 1]}]},
        scripts=24,
        section=header + bytes(8) + b"\x02\x00" + script + bytes(6),
    )
    timeline = {
        "loopFrom": 0,
        "frames": [
            {"duration": 100, "dx": 0, "dy": 0},
            {"duration": 100, "dx": 8, "dy": -4},
        ],
    }
    return source, timeline


class MotionTests(unittest.TestCase):
    def test_interpolate_without_extending_clip(self):
        _, timeline = fixture()
        frames = timeline["frames"]
        self.assertEqual(
            list(motion_tracks.interpolate(frames, 4, 0)),
            [(0, 0), (4, -2), (8, -4), (4, -2)],
        )
        frames[1]["duration"] = 300
        self.assertEqual(list(motion_tracks.interpolate(frames, 4, 0))[1], (8, -4))

    def test_key_uses_script_offset_original_step_and_remaining_ticks(self):
        source, timeline = fixture()
        tracks = motion_tracks.Tracks()
        tracks.add(source, 0, timeline)
        pack = tracks.files()["motion/offsets.pk4"]
        with zipfile.ZipFile(BytesIO(pack)) as archive:
            rows = archive.read(motion_tracks.PATH)
        offsets = {k: (x, y) for k, x, y in struct.iter_unpack("<Qbb", rows)}
        self.assertEqual(len(offsets), 7)
        key = motion_tracks.update(14695981039346656037, source.section)
        self.assertEqual(
            offsets[motion_tracks.update(key, bytes([2, 0, 1, 4]))], (8, -4)
        )
        self.assertEqual(timeline["motion"], "exported")

    def test_fallback_for_conflicts_invalid_and_unedited(self):
        source, timeline = fixture()
        tracks = motion_tracks.Tracks()
        tracks.add(source, 0, timeline)
        _, other = fixture()
        other["frames"][1]["dx"] = -4
        tracks.add(source, 0, other)
        self.assertEqual([x["motion"] for x in (timeline, other)], ["conflict"] * 2)
        self.assertEqual(tracks.files(), {})
        for value in (0, 33, -300):
            tracks = motion_tracks.Tracks()
            _, current = fixture()
            current["frames"][1].update(dx=value, dy=0)
            tracks.add(source, 0, current)
            self.assertEqual(tracks.files(), {})
            self.assertEqual(current.get("motion"), "unsupported" if value else None)

    @unittest.skipUnless(
        all(
            os.getenv(k)
            for k in ("MOTION_BINARY", "MOTION_PACK", "MOTION_SEED", "BOF3_DISC")
        ),
        "requires Enhanced, edited Ryu field pack, camp save fixture and disc",
    )
    def test_retail_offset_changes_only_video(self):
        with tempfile.TemporaryDirectory() as tmp:
            work = Path(tmp)
            toggles.prepare(work)
            enabled = Path(os.environ["MOTION_PACK"])
            invalid = work / "bad.pk4"
            with zipfile.ZipFile(enabled) as pack:
                data = pack.read(motion_tracks.PATH)
            write_pack(invalid, {motion_tracks.PATH: data + bytes(1)})

            def play(name, pack=None):
                out = work / name
                shutil.copytree(os.environ["MOTION_SEED"], out / "saves")
                env = dict(
                    os.environ,
                    XDG_CONFIG_HOME=str(out),
                    BOF3_SAVE_DIR=str(out / "saves"),
                    SDL_VIDEO_DRIVER="offscreen",
                    SDL_AUDIO_DRIVER="dummy",
                )
                cmd = [
                    os.environ["MOTION_BINARY"],
                    "--headless",
                    "--fast-cd-load",
                    "--internal-res",
                    "2",
                    "--mods-dir",
                    work / "mods",
                    "--mod",
                    "fieldscan",
                    "--input",
                    work / "tour.txt",
                    "--frames",
                    "3400",
                    "--shot",
                    "2500,2700,3263",
                    "--out",
                    out,
                ]
                if pack:
                    cmd.extend(["--pack", pack])
                if pack != invalid:
                    cmd.extend(["--digest-log", out / "digest.tsv"])
                subprocess.run(
                    [*cmd, os.environ["BOF3_DISC"]],
                    env=env,
                    check=True,
                    capture_output=True,
                    timeout=240,
                )
                return [
                    (out / f"shot-{tick}.png").read_bytes()
                    for tick in (2500, 2700, 3263)
                ]

            base = play("base")
            moved = play("moved", enabled)
            self.assertEqual(base, play("fallback", invalid))
            self.assertEqual(base[1], moved[1])
            self.assertNotEqual(base[2], moved[2])

            def simulation(name):
                with (work / name / "digest.tsv").open() as stream:
                    rows = list(csv.DictReader(stream, delimiter="\t"))
                self.assertEqual(len(rows), 3400)
                for row in rows:
                    del row["vram"]
                return rows

            self.assertEqual(simulation("base"), simulation("moved"))
