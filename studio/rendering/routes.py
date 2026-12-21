"""Prepare Enhanced replay inputs and check the recorded route outcomes."""

import json
import os
import re
import tempfile
from functools import cache
from pathlib import Path
from runpy import run_path

from ..paths import MODS_DIR, build_root, enhanced_root, studio_root
from ..project.config import load

ROUTES = MODS_DIR / "build/routes"


def capture_env(work: str | Path) -> dict[str, str]:
    """Isolate preferences and cards while retaining the driver’s shared shader cache."""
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


@cache
def _route_tool(root):
    path = root / "tools/route.py"
    if not path.is_file():
        raise FileNotFoundError(
            f"Missing {path}. Set BOF3_ENHANCED_ROOT to an Enhanced checkout."
        )
    return run_path(str(path))


def ensure_route(name: str, *, root: Path | None = None) -> Path:
    """Return a flattened route, creating missing inputs without replacing local edits."""
    if not re.fullmatch(r"[a-z0-9][a-z0-9_-]*", name):
        raise ValueError(f"Invalid route name: {name}")
    root = root or studio_root()
    directory = ROUTES
    if project := load(root):
        from ..pipeline_inputs import check_build

        directory = Path(os.getenv("BOF3_ROUTE_DIR") or build_root(root) / "routes")
        check_build(directory.parent, project, create=True)
    path = directory / f"{name}.txt"
    if path.is_file():
        return path
    tool = _route_tool(enhanced_root())
    source = "h3-start.txt" if name == "fields" else path.name
    text = tool["load"](tool["ROUTES_DIR"] / source).flat
    if name == "fields":
        # Stop in camp before the first movement so the field scan can take over.
        text, movement, _ = text.partition("hold down left")
        if not movement:
            raise ValueError("Camp route has changed")
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=path.parent) as temp:
        staged = Path(temp) / path.name
        staged.write_text(text, encoding="utf-8")
        staged.replace(path)
    return path
