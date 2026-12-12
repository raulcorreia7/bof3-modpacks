"""Verify a fresh Enhanced Dauna exterior replay with the Light profile and seed 42."""

import argparse
import json
from pathlib import Path


def verify(root: Path, plugin: str) -> None:
    report = json.loads((root / "report.json").read_text(encoding="utf-8"))
    log = (root / "log.txt").read_text(encoding="utf-8")
    if report["vblanks"] != 15300 or "Rejected callback" in log:
        raise ValueError("Incomplete replay or rejected callback")
    images = iter(entry["image"] for entry in report["images"])
    for marker in (
        "emi/world00/area024/14",
        "emi/boss/boss001/13",
        "emi/boss/boss004/13",
        "emi/world00/area002/09",
    ):
        if marker not in images:
            raise ValueError(f"Missing or out-of-order scene {marker}")
    messages = [line for line in log.splitlines() if "  plugin  frame " in line]
    if plugin in ("nightfall", "multi"):
        expected = [
            "Nightfall | Ash",
            "Glass Chapel",
            "Elite won | Ash | +18 EXP +22 Z",
            "Iron Choir",
        ]
    else:
        expected = ["Teepo - I'll keep watch. You lead."]
    if plugin == "multi":
        expected.extend(
            ["Teepo - I'll keep watch.", "Bounty | +9 EXP", "Wildcard | 2 Pickpocket"]
        )
        adjustments = [
            line.split("victory adjustments ")[1]
            for line in log.splitlines()
            if "victory adjustments " in line
        ]
        if adjustments != [
            "exp=0 zenny=0 restore=true",
            "exp=26 zenny=72 restore=true",
        ]:
            raise ValueError(f"Unexpected combined victory changes {adjustments}")
    for fragment in expected:
        if sum(fragment in line for line in messages) != 1:
            raise ValueError(f"Expected one occurrence of {fragment!r}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("plugin", choices=("nightfall", "teepo", "multi"))
    parser.add_argument("observations", type=Path)
    args = parser.parse_args()
    verify(args.observations, args.plugin)
