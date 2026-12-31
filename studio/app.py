"""Build the same Rune editor for a Studio HTTP project."""

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import tempfile
import tomllib
from pathlib import Path
from threading import RLock

from . import app_catalog
from .desktop import NATIVE
from .paths import MODS_DIR, studio_root
from .project import regroup

TARGET = "wasm32-unknown-unknown"
MARKER = ".rune-studio"
BUNDLE_LOCK = RLock()


def bindgen():
    with (NATIVE / "Cargo.lock").open("rb") as source:
        packages = tomllib.load(source)["package"]
    pin = next(pkg["version"] for pkg in packages if pkg["name"] == "wasm-bindgen")
    local = MODS_DIR / "build/tools/bin"
    lookup = os.pathsep.join((str(local), os.environ.get("PATH", "")))
    command = shutil.which("wasm-bindgen", path=lookup)
    if command:
        version = subprocess.check_output([command, "--version"], text=True).split()
        if version and version[-1] == pin:
            return command
    raise FileNotFoundError(
        f"Install the matching CLI with cargo install wasm-bindgen-cli --version {pin}"
        " --locked --root build/tools"
    )


def build(profile):
    command = [
        "cargo",
        "build",
        "--locked",
        "--lib",
        "--profile",
        profile,
        "--target",
        TARGET,
    ]
    subprocess.run(command, cwd=NATIVE, check=True)
    target = NATIVE / os.environ.get("CARGO_TARGET_DIR", "target")
    return target / TARGET / profile / "bof3_hd_studio.wasm"


def fonts(output):
    metadata = subprocess.check_output(
        [
            "cargo",
            "metadata",
            "--locked",
            "--format-version",
            "1",
            "--filter-platform",
            TARGET,
        ],
        cwd=NATIVE,
    )
    packages = json.loads(metadata)["packages"]
    manifest = next(
        p["manifest_path"] for p in packages if p["name"] == "rune-text-fonts"
    )
    source = Path(manifest).parent / "assets"
    shutil.copyfile(source / "Inter-LICENSE.txt", output / "Inter-LICENSE.txt")
    for weight in ("Regular", "Medium", "SemiBold"):
        face = f"Inter-{weight}.ttf"
        shutil.copyfile(source / "web" / face, output / face)


def compile_app(output, profile):
    cli = bindgen()
    wasm = build(profile)
    subprocess.run(
        [
            cli,
            "--target",
            "web",
            "--no-typescript",
            "--remove-name-section",
            "--remove-producers-section",
            "--out-name",
            "studio",
            "--out-dir",
            output,
            wasm,
        ],
        check=True,
    )
    fonts(output)
    shutil.copyfile(NATIVE / "web/index.html", output / "index.html")
    shutil.copyfile(NATIVE / "desktop/studio.svg", output / "studio.svg")


def valid_revision(value):
    return re.fullmatch(r"[a-f0-9]{24}", value) is not None


def fingerprint(bundle):
    digest = hashlib.sha256()
    for path in sorted(bundle.rglob("*")):
        if path.is_file():
            digest.update(path.relative_to(bundle).as_posix().encode())
            with path.open("rb") as stream:
                digest.update(hashlib.file_digest(stream, "sha256").digest())
    return digest.hexdigest()[:24]


def _revision(bundle: Path, page: str, revision: str) -> None:
    marker = 'data-revision=""'
    if page.count(marker) != 1:
        raise ValueError("Missing Rune reload marker")
    (bundle / MARKER).write_text(revision, encoding="ascii")
    (bundle / "index.html").write_text(
        page.replace(marker, f'data-revision="{revision}"'), encoding="utf-8"
    )
    (bundle / "revision.json").write_text(
        json.dumps({"id": revision, "state": "ready"}), encoding="ascii"
    )


def _refresh(target: Path, bundle: Path) -> list[Path]:
    """Publish a catalog and signal open Rune clients without replacing the Wasm."""
    changes = [target / "catalog"]
    if not (target / "revision.json").is_file():
        return changes
    previous = (target / MARKER).read_text(encoding="ascii")
    page = target / "index.html"
    if (
        not valid_revision(previous)
        or page.is_symlink()
        or (target / "revision.json").is_symlink()
    ):
        raise ValueError("Invalid watched Rune application")
    template = page.read_text(encoding="utf-8").replace(
        f'data-revision="{previous}"', 'data-revision=""'
    )
    # The catalog also refers to media replaced in place outside the app folder.
    revision = hashlib.sha256(
        (previous + fingerprint(bundle)).encode("ascii")
    ).hexdigest()[:24]
    _revision(bundle, template, revision)
    return changes + [target / name for name in (MARKER, "index.html", "revision.json")]


def install(root, profile="web", *, catalog_only=False, watch=False):
    """Replace the managed bundle only after both compilation and indexing succeed."""
    root = root.resolve(strict=True)
    target = root / "app"
    marker = target / MARKER
    if target.is_symlink() or (
        target.exists() and (marker.is_symlink() or not marker.is_file())
    ):
        raise ValueError(f"Unmanaged web directory {target}")
    if catalog_only and not marker.exists():
        raise ValueError("Build the editor once before refreshing its catalog")
    with tempfile.TemporaryDirectory(dir=root) as work:
        stage = Path(work)
        bundle = stage / "app"
        bundle.mkdir()
        if not catalog_only:
            compile_app(bundle, profile)
        app_catalog.publish(root, bundle / "catalog")
        if catalog_only:
            changes = _refresh(target, bundle)
        else:
            revision = fingerprint(bundle)
            if watch:
                if (
                    target / "revision.json"
                ).is_file() and marker.read_text() == revision:
                    return target
                _revision(
                    bundle,
                    (bundle / "index.html").read_text(encoding="utf-8"),
                    revision,
                )
            else:
                (bundle / MARKER).write_text(revision, encoding="ascii")
            changes = [target]
        with BUNDLE_LOCK:
            regroup.publish(root, stage, changes, ())
    return target


def publish_site(root: Path):
    """Refresh the shared browser editor and retain an active watch session."""
    return install(root, watch=(root / "app/revision.json").is_file())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=studio_root())
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--dev", action="store_true", help="Fast incremental build")
    mode.add_argument("--catalog-only", action="store_true", help="Refresh metadata")
    args = parser.parse_args()
    try:
        path = install(
            args.root, "web-dev" if args.dev else "web", catalog_only=args.catalog_only
        )
    except (OSError, ValueError, subprocess.CalledProcessError) as err:
        parser.error(str(err))
    print(
        f"Rune browser editor ready at {path}. "
        "Serve with bof3-edit serve (bof3-tools) or open browser Studio in bof3-previews."
    )


if __name__ == "__main__":
    main()
