"""Install Studio in a project with a disposable native executable."""

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from .. import desktop, serve


@unittest.skipUnless(sys.platform.startswith("linux"), "Linux desktop shortcut")
class DesktopInstall(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve() / "Project space"
        self.root.mkdir()
        self.binary = self.root / "editor"
        self.binary.write_text(
            '#!/bin/sh\nprintf "%s\\n" "$BOF3_MODPACKS_ROOT" "$BOF3_STUDIO_MODS" "$BOF3_STUDIO_TAB"\n'
        )
        self.binary.chmod(0o700)

    def test_launch_from_elsewhere_and_move_project(self):
        launcher = desktop.install(self.binary, self.root)
        env = dict(os.environ, BOF3_MODPACKS_ROOT="/other", BOF3_STUDIO_TAB="effects")
        env.pop("BOF3_STUDIO_MODS", None)
        output = subprocess.check_output([launcher], cwd="/", env=env, text=True)
        self.assertEqual(
            output.splitlines(), [str(self.root), str(desktop.TOOLS), "effects"]
        )
        moved = self.root.rename(self.root.with_name("Moved 'project'"))
        env["BOF3_STUDIO_MODS"] = str(moved / "absent")
        output = subprocess.check_output(
            [moved / "desktop/run-studio"], cwd="/", env=env, text=True
        )
        self.assertEqual(
            output.splitlines(), [str(moved), str(moved / "absent"), "effects"]
        )

    def test_override_tab_on_installed_editor(self):
        launcher = desktop.install(self.binary, self.root)
        env = dict(os.environ, BOF3_STUDIO_TAB="effects")
        output = subprocess.check_output(
            [launcher, "--tab", "field"], cwd="/", env=env, text=True
        )
        self.assertEqual(output.splitlines()[2], "field")

    def test_editor_can_start_without_an_installed_project(self):
        missing = self.root / "not created yet"
        with patch.object(desktop.subprocess, "run") as process:
            process.return_value.returncode = 0
            self.assertEqual(desktop.launch(self.binary, missing, "home"), 0)
            self.assertEqual(
                process.call_args.kwargs["env"]["BOF3_MODPACKS_ROOT"], str(missing)
            )
        self.assertFalse(missing.exists())
        with self.assertRaises(NotADirectoryError):
            desktop.install(self.binary, missing)
        with self.assertRaises(NotADirectoryError):
            desktop.launch(self.binary, self.binary, "home")

    def test_play_defaults_and_explicit_controls(self):
        folder = desktop.install(self.binary, self.root).parent
        portrait = self.root / "editions/rework/packs/rework-portraits-01.pk4"
        portrait.parent.mkdir(parents=True)
        portrait.touch()
        self.binary.write_text('#!/bin/sh\nprintf "%s\\n" "$@"\n')
        env = dict(
            os.environ,
            BOF3_STUDIO_PYTHON=str(self.binary),
            BOF3_STUDIO_MODS=str(desktop.TOOLS),
        )
        default = ["--edition", "revamp", "--mix", "portraits=rework"]
        for options, prefix in [
            ([], default),
            (
                ["--binary", "game", "--disc", "disc.cue", "--addon", "battle-chain"],
                default,
            ),
            (["--profile", "radiant", "--", "--frames", "10"], default),
            (["--group", "title"], default[:2]),
            (["--control=original"], []),
            (["--media-only"], []),
            (["--edition", "bicubic"], []),
        ]:
            with self.subTest(options=options):
                output = subprocess.check_output(
                    [folder / "run-play", *options], cwd="/", env=env, text=True
                )
                self.assertEqual(
                    output.splitlines(),
                    ["-P", "-m", "studio", "launch", *prefix, *options],
                )

    def test_private_files_and_repeatable_refresh(self):
        folder = desktop.install(self.binary, self.root).parent
        for file in folder.iterdir():
            self.assertFalse(file.is_symlink())
            self.assertNotIn(str(self.root), file.read_text())
            if file.name == ".tools":
                self.assertFalse(Path(file.read_text()).is_absolute())
                self.assertEqual(file.stat().st_mode & 0o777, 0o600)
            else:
                self.assertNotIn(str(desktop.TOOLS), file.read_text())
            with self.assertRaisesRegex(ValueError, "Private"):
                serve.asset(self.root, f"desktop/{file.name}")
        note = folder / "notes"
        note.write_text("keep")
        self.binary.write_text("#!/bin/sh\nexit 12\n")
        launcher = desktop.install(self.binary, self.root)
        self.assertEqual(subprocess.call([launcher]), 12)
        self.assertEqual(note.read_text(), "keep")

    def test_failed_stage_keeps_previous_binary_and_rejects_symlink(self):
        folder = desktop.install(self.binary, self.root).parent
        editor = folder / desktop.APP
        before = editor.read_bytes()
        self.binary.write_text("new")
        with (
            patch.object(desktop, "NATIVE", self.root / "absent"),
            self.assertRaises(OSError),
        ):
            desktop.install(self.binary, self.root)
        self.assertEqual(editor.read_bytes(), before)
        editor.unlink()
        editor.symlink_to(self.binary)
        with self.assertRaises(OSError):
            desktop.install(self.binary, self.root)
        self.assertEqual(self.binary.read_text(), "new")
