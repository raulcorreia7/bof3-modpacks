# SPDX-License-Identifier: LicenseRef-MITNC-1.0
"""Play with selected mods and build new replacements after a clean exit."""

import argparse
import subprocess
import sys
import tempfile
from pathlib import Path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("binary", "disc", "comfy", "models", "packs", "sessions"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    args.sessions.mkdir(parents=True, exist_ok=True)
    session = Path(tempfile.mkdtemp(prefix="session-", dir=args.sessions))
    captures = session / "captures"
    subprocess.run(
        [
            args.binary,
            "--mods-dir",
            args.packs,
            "--internal-res",
            "2",
            "--set",
            "video.texture_scale=4x",
            "--set",
            "video.texture_policy=all",
            "--dump-textures",
            captures,
            args.disc,
        ],
        check=True,
    )
    subprocess.run(
        [
            sys.executable,
            Path(__file__).with_name("faithful.py"),
            args.comfy,
            args.models,
            session / "output",
            "--extend",
            args.packs,
            f"exploration={captures}",
        ],
        check=True,
    )


if __name__ == "__main__":
    main()
