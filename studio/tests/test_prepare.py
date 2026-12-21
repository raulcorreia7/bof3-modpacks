"""Portable offline extraction driver tests, without a game or external kit."""

import io
import os
import sys
import unittest
from contextlib import redirect_stderr
from pathlib import Path
from unittest.mock import patch

from .. import prepare


class Preparation(unittest.TestCase):
    def test_installed_console_script_outside_path(self):
        with (
            patch.object(prepare.sysconfig, "get_path", return_value="/scripts"),
            patch.object(
                prepare.shutil, "which", side_effect=[None, "installed"]
            ) as lookup,
        ):
            self.assertEqual(prepare.executable(None), "installed")
            lookup.assert_called_with("remaster", path="/scripts")

    @patch.dict(os.environ, REMASTER_CLI=sys.executable)
    @patch.object(prepare.subprocess, "run")
    def test_environment_and_stage_options(self, run):
        root = Path("fresh project")
        options = ["-i", "USA disc.cue", "--bof3-bin=custom", "--bof3-ffi", "custom.so"]
        with patch.object(
            sys, "argv", ["prepare", "--root", str(root), "extract", *options]
        ):
            prepare.main()
        run.assert_called_once_with(
            [
                sys.executable,
                "extract",
                "--offline",
                "-w",
                root / "work",
                "-o",
                root / "out",
                *options,
            ],
            check=True,
        )

    @patch.dict(os.environ, REMASTER_CLI="missing-extraction-executable")
    @patch.object(prepare.subprocess, "run")
    def test_override_and_invalid_configuration(self, run):
        with patch.object(
            sys, "argv", ["prepare", "--tool", sys.executable, "render", "--help"]
        ):
            prepare.main()
        command = run.call_args.args[0]
        self.assertEqual(command[:3], [sys.executable, "render", "--offline"])
        self.assertNotIn("--bof3-bin", command)
        run.reset_mock()
        with (
            patch.object(sys, "argv", ["prepare", "extract"]),
            redirect_stderr(io.StringIO()) as errors,
            self.assertRaises(SystemExit),
        ):
            prepare.main()
        self.assertIn("REMASTER_CLI", errors.getvalue())
        run.assert_not_called()
