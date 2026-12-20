"""Run a repeatable, isolated USA disc comparison through the actual launcher."""

import argparse
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from .styles import EDITIONS

SHOTS = "1000,1500,1850,3500,8000,16000,24000,32000,44600,47000,56100,56700,57250,58700,61000"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("edition", choices=EDITIONS)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument(
        "--input", type=Path, default=Path("build/routes/yraall-party-shop-battle.txt")
    )
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as saves:
        subprocess.run(
            [
                sys.executable,
                "-m",
                "studio.launch",
                "--edition",
                args.edition,
                "--",
                "--headless",
                "--fast-cd-load",
                "--out",
                args.out,
                "--input",
                args.input,
                "--frames",
                "62000",
                "--shot",
                SHOTS,
            ],
            env=dict(
                os.environ,
                BOF3_SAVE_DIR=saves,
                SDL_VIDEO_DRIVER="offscreen",
                SDL_AUDIO_DRIVER="dummy",
            ),
            check=True,
        )

    log = (args.out / "log.txt").read_text()
    report = json.loads((args.out / "report.json").read_text())
    if "timeout" in log.lower() or not any(
        "area029/" in row["image"] for row in report["images"]
    ):
        raise RuntimeError(
            f"Replay missed the expected route. Inspect {args.out}/log.txt"
        )
    if not all((args.out / f"shot-{tick}.png").exists() for tick in SHOTS.split(",")):
        raise RuntimeError("Missing replay frames")


if __name__ == "__main__":
    main()
