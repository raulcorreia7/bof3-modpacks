# SPDX-License-Identifier: LicenseRef-MITNC-1.0
"""Isolate capture settings and reject failed Enhanced replay reports."""

import json
import os
from pathlib import Path


def capture_env(work: str | Path) -> dict[str, str]:
    """Isolate preferences and cards while retaining the shared shader cache."""
    root = Path(work).resolve()
    return dict(
        os.environ,
        XDG_CONFIG_HOME=str(root),
        XDG_DATA_HOME=str(root),
        BOF3_REPLAY_CONFIG_DIR=str(root / "bof3-port"),
        BOF3_SAVE_DIR=str(root / "saves"),
        SDL_VIDEO_DRIVER="offscreen",
        SDL_AUDIO_DRIVER="dummy",
    )


def route_error(log: str, report: dict | None = None) -> str | None:
    """Older Enhanced builds could reach the frame limit after a failed input."""
    if report is None:
        report = {}
    for text in (log, "\n".join(report.get("log_tail", ()))):
        if "route failed at line" in text or "timeout" in text.lower():
            return next(
                line
                for line in text.splitlines()
                if "route failed at line" in line or "timeout" in line.lower()
            )
    if (
        report.get("status", 0)
        or report.get("reason", "frames reached") != "frames reached"
    ):
        return (
            f"{report.get('reason', 'replay failed')} (status {report.get('status')})"
        )
    counts = report.get("counts", {})
    if counts.get("no_native") or counts.get("low_read_sites"):
        return "missing native calls or low memory reads"
    return None


def checked_report(folder: Path) -> dict:
    """Reject failed captures before reusing a recording or its rendered files."""
    report = json.loads((folder / "report.json").read_bytes())
    log = folder / "log.txt"
    if failure := route_error(log.read_text() if log.is_file() else "", report):
        raise ValueError(f"Invalid replay in {folder}: {failure}")
    return report
