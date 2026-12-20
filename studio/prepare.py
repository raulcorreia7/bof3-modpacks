"""Run offline extraction, conversion or Blender rendering in a studio project."""

import argparse
import os
import subprocess
from pathlib import Path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tool", default=os.environ.get("REMASTER_CLI", "remaster"))
    parser.add_argument("--root", type=Path, default=Path.home() / "bof3-studio")
    parser.add_argument("stage", choices=("extract", "prepare", "render"))
    parser.add_argument(
        "options",
        nargs=argparse.REMAINDER,
        help="Stage options. Use STAGE --help to list them.",
    )
    args = parser.parse_args()
    command = [
        args.tool,
        args.stage,
        "--offline",
        "-w",
        args.root / "work",
        "-o",
        args.root / "out",
    ]
    if args.stage != "render":
        tools = Path(__file__).resolve().parents[1] / "build/tools"
        for flag, name in (("--bof3-bin", "bof3"), ("--bof3-ffi", "libbof3_ffi.so")):
            if (tools / name).is_file() and flag not in args.options:
                command.extend((flag, tools / name))
    subprocess.run([*command, *args.options], check=True)


if __name__ == "__main__":
    main()
