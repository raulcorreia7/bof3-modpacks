"""Watch the Rust workspace and keep serving the last successful browser build."""

import json
import os
import subprocess
import tempfile
import time
from pathlib import Path
from threading import Event

from . import app, app_catalog
from .desktop import NATIVE
from .paths import STUDIO_DIR
from .project import indexes
from .project.config import FILE
from .styles import EDITIONS


def sources():
    yield STUDIO_DIR / "navigation.json"
    yield STUDIO_DIR / "stages.json"
    yield STUDIO_DIR / "editions.json"
    yield STUDIO_DIR / "showcase.json"
    for name in ("Cargo.toml", "Cargo.lock", "build.rs"):
        yield NATIVE / name
    yield from (NATIVE / "src").rglob("*.rs")
    yield from (NATIVE / "web").rglob("*")


def catalogs(root: Path):
    # Watch the published indexes instead of traversing millions of image files.
    for path in (
        *app_catalog.FIXED,
        FILE,
        "originals/textures.json",
        "frames/index.json",
    ):
        yield root / path
    for folder in indexes.CATALOGS:
        for suffix in ("json", "js", "sha256"):
            yield root / folder / ("index." + suffix)
    for edition in EDITIONS:
        yield root / "editions" / edition / "packs/catalog.json"


def snapshot(files):
    entries = {}
    for path in files:
        try:
            info = path.stat()
        except FileNotFoundError:
            continue
        entries[path] = (info.st_mtime_ns, info.st_size)
    return entries


def status(root: Path, phase: str):
    directory = root / "app"
    marker = directory / app.MARKER
    if directory.is_symlink() or marker.is_symlink() or not marker.is_file():
        return
    revision = marker.read_text(encoding="ascii").strip()
    if not app.valid_revision(revision):
        return
    data = {"id": revision, "state": phase}
    with tempfile.NamedTemporaryFile(dir=directory, mode="w", delete=False) as handle:
        json.dump(data, handle)
    os.replace(handle.name, directory / "revision.json")


def rebuild(root, profile, *, catalog_only=False):
    start = time.monotonic()
    status(root, "building")
    try:
        app.install(root, profile, catalog_only=catalog_only, watch=True)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        status(root, "failed")
        print(f"Studio kept the previous build. {error}", flush=True)
        return False
    status(root, "ready")
    print(f"Updated Rune Studio in {time.monotonic() - start:.2f}s", flush=True)
    return True


def run(root, stop: Event, profile="web-dev", *, on_build=None):
    # A single compiler owns the output even when localhost and LAN are both bound.
    def state():
        return snapshot(sources()), snapshot(catalogs(root))

    def published():
        return snapshot([root / "app" / app.MARKER])

    seen = state()
    ready = rebuild(root, profile)
    if ready and on_build:
        on_build(root)
    installed = published()
    while not stop.wait(0.35):
        current = state()
        if current == seen:
            installed = published()
            continue
        if stop.wait(0.25) or state() != current:
            continue
        data_only = ready and current[0] == seen[0]
        # The project CLI may have already published this change atomically.
        if not (data_only and installed != published()):
            ready = rebuild(root, profile, catalog_only=data_only)
            if ready and not data_only and on_build:
                on_build(root)
        seen = current
        installed = published()
