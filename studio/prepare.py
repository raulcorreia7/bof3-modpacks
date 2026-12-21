"""Run offline extraction, conversion or Blender rendering in a studio project."""

import argparse
import os
import shutil
import subprocess
import sysconfig
from pathlib import Path

from .paths import MODS_DIR, studio_root


def executable(tool):
    """Honor explicit overrides even when the default command is installed."""
    if tool:
        return shutil.which(os.path.expanduser(tool))
    return shutil.which("remaster") or shutil.which(
        "remaster", path=sysconfig.get_path("scripts")
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--tool",
        default=os.getenv("REMASTER_CLI"),
        help="Compatible offline executable (defaults to REMASTER_CLI or the installed remaster command)",
    )
    parser.add_argument("--root", type=Path, default=studio_root())
    parser.add_argument("stage", choices=("extract", "prepare", "render"))
    parser.add_argument(
        "options",
        nargs=argparse.REMAINDER,
        help="Stage options. Use STAGE --help to list them.",
    )
    args = parser.parse_args()
    tool = executable(args.tool)
    if not tool:
        parser.error(
            f"Cannot run {args.tool or 'remaster'!r}. Set REMASTER_CLI or pass --tool before the stage."
        )
    command = [
        tool,
        args.stage,
        "--offline",
        "-w",
        args.root / "work",
        "-o",
        args.root / "out",
    ]
    if args.stage != "render":
        tools = MODS_DIR / "build/tools"
        options = {value.partition("=")[0] for value in args.options}
        for flag, name in (("--bof3-bin", "bof3"), ("--bof3-ffi", "libbof3_ffi.so")):
            if (tools / name).is_file() and flag not in options:
                command.extend((flag, tools / name))
    subprocess.run([*command, *args.options], check=True)


if __name__ == "__main__":
    main()
