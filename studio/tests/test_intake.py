"""Portable project disc intake, local CUE handling and rollback."""

import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from studio import paths
from studio.project import config, disc, intake, manage


def disc_fixture(folder):
    archive = folder / "BIN/WORLD00/AREA024.EMI"
    archive.parent.mkdir(parents=True)
    archive.write_bytes(b"area")
    (folder / "SLUS_004.22").write_bytes(b"program")
    (folder / "unmanaged.txt").write_text("extra")


class IntakeTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.base = Path(temp.name).resolve()
        self.root = self.base / "My project"
        self.root.mkdir()
        (self.root / "drafts").mkdir()
        (self.root / "drafts/design.txt").write_text("Keep")
        self.config = config.initial("Test")
        config.save(self.root, self.config)
        self.tree = self.base / "source tree"
        disc_fixture(self.tree)
        self.image = self.base / "disc.bin"
        self.image.write_bytes(b"image")
        self.sheet = self.base / "Game.cue"

    def extract(self, command, **_):
        self.assertEqual(command[1:3], ["disc", "extract"])
        local = command[command.index("--input") + 1]
        self.assertEqual(local.parent.name, "input")
        self.assertTrue(local.is_relative_to(self.root))
        self.assertFalse(local.samefile(self.base / local.name))
        disc_fixture(command[command.index("--output") + 1])
        return subprocess.CompletedProcess(command, 0)

    def untouched(self):
        self.assertEqual(
            {p.name for p in self.root.iterdir()}, {"drafts", "studio.json"}
        )
        self.assertEqual((self.root / "drafts/design.txt").read_text(), "Keep")
        self.assertEqual(config.load(self.root), self.config)

    def test_project_ids_and_checksums_must_be_strings(self):
        image = {
            "kind": "image",
            "path": "input/disc.bin",
            "files": 2,
            "sha256": "1" * 64,
            "inputSha256": "2" * 64,
        }
        config.validate({**self.config, "source": image})
        for change in (
            {"id": 10**31},
            {"source": None},
            {"source": {}},
            {"source": {**image, "sha256": 10**63}},
            {"source": {**image, "inputSha256": 10**63}},
        ):
            with self.subTest(change=change), self.assertRaises(ValueError):
                config.save(self.root, {**self.config, **change})
        self.untouched()

    def test_tree_is_independent_and_portable(self):
        with patch.object(intake.subprocess, "run") as tool:
            record = intake.install(self.root, self.tree)
            tool.assert_not_called()
        self.assertEqual(record["kind"], "tree")
        self.assertEqual(record["path"], "disc")
        self.assertEqual(record["files"], 2)
        self.assertFalse((self.root / "input").exists())
        self.assertFalse((self.root / "disc/unmanaged.txt").exists())
        self.assertEqual(config.load(self.root), self.config)
        config.save(self.root, {**self.config, "source": record})
        moved = self.root.rename(self.base / "elsewhere")
        self.assertEqual(paths.disc_for(moved), moved / "disc")
        self.assertEqual(record["sha256"], intake.tree_stamp(moved / "disc"))
        self.assertRegex(record["sha256"], "^[a-f0-9]{64}$")
        (moved / "disc/SLUS_004.22").write_bytes(b"changed")
        self.assertEqual((self.tree / "SLUS_004.22").read_bytes(), b"program")
        with self.assertRaises(ValueError):
            intake.tree_stamp(moved / "disc")

    def test_cue_tracks_are_copied_once_and_survive_a_move(self):
        audio = self.base / "tracks/Track 2.bin"
        audio.parent.mkdir()
        audio.write_bytes(b"sound")
        original = (
            b"REM Test\r\n\r\nFILE disc.bin BINARY\r\n  TRACK 01 MODE2/2352\r\n"
            b'  file "tracks\\Track 2.bin" BINARY\r\n  TRACK 02 AUDIO\r\n'
            b"FILE disc.bin BINARY\r\n  TRACK 03 AUDIO\r\n"
        )
        self.sheet.write_bytes(original)
        with patch.object(intake.subprocess, "run", side_effect=self.extract):
            record = intake.install(self.root, self.sheet, tool=sys.executable)
        self.assertEqual(record["kind"], "image")
        self.assertEqual(record["path"], "input/Game.cue")
        self.assertEqual(self.sheet.read_bytes(), original)
        config.save(self.root, {**self.config, "source": record})
        moved = self.root.rename(self.base / "relocated")
        local = paths.disc_for(moved, allow_tree=False)
        self.assertEqual(local.read_bytes(), original.replace(b"\\", b"/"))
        for track in [audio, self.image]:
            copy = local.parent / track.relative_to(self.base)
            self.assertFalse(copy.samefile(track))
            self.assertEqual(copy.read_bytes(), track.read_bytes())
        self.assertEqual(intake.tree_stamp(moved / "disc"), record["sha256"])
        self.assertFalse(any(p.is_symlink() for p in moved.rglob("*")))
        self.assertEqual(intake.input_stamp(local.parent), record["inputSha256"])
        manage.inspect(moved, verify=True)
        changed = local.parent / "tracks/Track 2.bin"
        changed.write_bytes(b"other")
        with self.assertRaisesRegex(ValueError, "image or track"):
            manage.inspect(moved, verify=True)
        changed.unlink()
        with self.assertRaisesRegex(ValueError, "image or track"):
            manage.inspect(moved, verify=True)
        changed.symlink_to(audio)
        with self.assertRaisesRegex(ValueError, "local input"):
            manage.inspect(moved, verify=True)

    def test_bare_images_share_the_normalized_tree_stamp(self):
        baseline = intake.install(self.root, self.tree)
        for suffix in [".bin", ".ISO"]:
            with self.subTest(suffix=suffix):
                self.root = self.base / ("project" + suffix)
                self.root.mkdir()
                source = self.image.with_suffix(suffix)
                source.write_bytes(b"image")
                with patch.object(intake.subprocess, "run", side_effect=self.extract):
                    record = intake.install(self.root, source, tool=sys.executable)
                self.assertEqual(record["sha256"], baseline["sha256"])
                self.assertEqual(record["path"], f"input/{source.name}")
                self.assertEqual((self.root / record["path"]).read_bytes(), b"image")

    def test_unsafe_missing_and_invalid_tracks_fail_before_extraction(self):
        unsafe = [
            str(self.image),
            "../other.bin",
            r"..\other.bin",
            r"C:\drive.bin",
            r"\\server\share\track.bin",
            "Game.cue",
            "",
            "missing.bin",
        ]
        with patch.object(intake.subprocess, "run") as tool:
            for track in unsafe:
                with self.subTest(track=track):
                    self.sheet.write_text(f'FILE "{track}" BINARY\n')
                    with self.assertRaises((ValueError, OSError)):
                        intake.install(self.root, self.sheet, tool=sys.executable)
                    self.untouched()
            for text in ['FILE "broken', "TRACK 01 MODE2/2352", "FILE"]:
                self.sheet.write_text(text)
                with self.assertRaises(ValueError):
                    intake.install(self.root, self.sheet, tool=sys.executable)
            tool.assert_not_called()

    def test_rejects_source_or_track_links(self):
        link = self.base / "link.bin"
        link.symlink_to(self.image)
        self.sheet.write_text('FILE "link.bin" BINARY\n')
        directory = self.base / "linked"
        directory.symlink_to(self.tree, target_is_directory=True)
        for source in [self.sheet, link, directory]:
            with self.subTest(source=source):
                with self.assertRaises(ValueError):
                    intake.install(self.root, source)
                self.untouched()

    def test_existing_inputs_or_disc_are_never_replaced(self):
        for name in ["disc", "input"]:
            dest = self.root / name
            dest.mkdir()
            for source in [self.tree, self.image]:
                with self.assertRaises(FileExistsError):
                    intake.install(self.root, source)
            dest.rmdir()
            dest.symlink_to(self.base / "absent", target_is_directory=True)
            with self.assertRaises(FileExistsError):
                intake.install(self.root, self.tree)
            self.assertTrue(dest.is_symlink())
            dest.unlink()
            self.untouched()

    def test_failed_extraction_and_missing_tool_do_not_publish(self):
        with self.assertRaisesRegex(ValueError, "bof3"):
            intake.install(self.root, self.image, tool=self.base / "missing")
        failure = subprocess.CompletedProcess([], 2, stderr="bad layout")
        with (
            patch.object(intake.subprocess, "run", return_value=failure),
            self.assertRaisesRegex(ValueError, "bad layout"),
        ):
            intake.install(self.root, self.image, tool=sys.executable)
        self.untouched()

    def test_second_publish_failure_rolls_back_first_folder(self):
        rename = Path.rename

        def fail_second(path, dest):
            if dest == self.root / "disc":
                raise OSError("second publish")
            return rename(path, dest)

        with (
            patch.object(intake.subprocess, "run", side_effect=self.extract),
            patch.object(Path, "rename", fail_second),
            self.assertRaisesRegex(OSError, "second publish"),
        ):
            intake.install(self.root, self.image, tool=sys.executable)
        self.untouched()

    def test_stamp_detects_untracked_missing_and_unsafe_manifest_files(self):
        intake.install(self.root, self.tree)
        folder = self.root / "disc"
        extra = folder / "extra"
        extra.write_text("untracked")
        with self.assertRaises(ValueError):
            intake.tree_stamp(folder)
        extra.unlink()
        (folder / "SLUS_004.22").unlink()
        with self.assertRaises(ValueError):
            intake.tree_stamp(folder)
        marker = folder / disc.MARKER
        data = json.loads(marker.read_bytes())
        data["../elsewhere"] = "0" * 64
        marker.write_text(json.dumps(data))
        with self.assertRaises(ValueError):
            intake.tree_stamp(folder)

    @unittest.skipUnless(
        shutil.which("bsdtar") and paths.bof3_tool(),
        "needs bsdtar and the public bof3 CLI",
    )
    def test_public_extractor_reads_a_moved_cooked_image(self):
        iso = self.base / "sample.iso"
        subprocess.run(
            [
                "bsdtar",
                "--format",
                "iso9660",
                "-cf",
                iso,
                "-C",
                self.tree,
                "BIN",
                "SLUS_004.22",
            ],
            check=True,
        )
        record = intake.install(self.root, iso)
        self.assertEqual(record["files"], 2)
        moved = self.root.rename(self.base / "relocated")
        target = self.base / "second"
        target.mkdir()
        self.assertEqual(intake.install(target, moved / record["path"]), record)
