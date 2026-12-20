"""Run a stage of the local asset pipeline."""

import argparse
import runpy
import sys

STAGES = {
    "Extract and index": ("prepare", "inventory"),
    "Make editable": (
        "build",
        "textures",
        "frames",
        "extend",
        "preview",
        "import_image",
    ),
    "Process": ("workflows", "revamp", "audio", "brightmaps", "materials"),
    "Inspect": ("replay", "scenes", "gallery", "verify"),
    "Edit and play": ("serve", "launch"),
}


def main():
    parser = argparse.ArgumentParser(
        description=__doc__,
        formatter_class=argparse.RawTextHelpFormatter,
        epilog="\n".join(
            f"{name:20} {'  '.join(commands)}" for name, commands in STAGES.items()
        ),
    )
    parser.add_argument("stage", choices=sum(STAGES.values(), ()), metavar="STAGE")
    args = parser.parse_args(sys.argv[1:2])
    del sys.argv[1]
    runpy.run_module(f"studio.{args.stage}", run_name="__main__")


if __name__ == "__main__":
    main()
