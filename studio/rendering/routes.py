"""Prepare local replay inputs from the route definitions shipped with Enhanced."""

import os
import re
import tempfile
from functools import cache
from pathlib import Path
from runpy import run_path

from ..paths import MODS_DIR, build_root, enhanced_root, studio_root
from ..project.config import load

ROUTES = MODS_DIR / "build/routes"


@cache
def _route_tool(root):
    path = root / "tools/route.py"
    if not path.is_file():
        raise FileNotFoundError(
            f"Missing {path}. Set BOF3_ENHANCED_ROOT to an Enhanced checkout."
        )
    return run_path(str(path))


def ensure_route(name: str) -> Path:
    """Return a flattened route, creating missing inputs without replacing local edits."""
    if not re.fullmatch(r"[a-z0-9][a-z0-9_-]*", name):
        raise ValueError(f"Invalid route name: {name}")
    root = studio_root()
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
