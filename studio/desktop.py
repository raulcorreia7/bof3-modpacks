"""Start the native Rune editor in a local Studio project."""

import argparse
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

from .paths import MODS_DIR, STUDIO_DIR, studio_root

TOOLS = MODS_DIR
NATIVE = STUDIO_DIR / "native"
APP = "bof3-hd-studio" + (".exe" if os.name == "nt" else "")
TABS = tuple(
    tool["id"] for tool in json.loads((STUDIO_DIR / "navigation.json").read_bytes())
)


def executable(build=False):
    target = NATIVE / os.environ.get("CARGO_TARGET_DIR", "target")
    if build:
        subprocess.run(
            ["cargo", "build", "--release", "--locked"], cwd=NATIVE, check=True
        )
    return target / "release" / APP


def launch(binary, root, tab):
    root = root.expanduser().resolve()
    binary = binary.expanduser().resolve()
    if not binary.is_file():
        raise FileNotFoundError(
            f"Missing editor {binary}. Run python -m studio desktop --build."
        )
    if root.exists() and not root.is_dir():
        raise NotADirectoryError(
            f"Choose an existing Studio project directory ({root})"
        )
    env = dict(
        os.environ,
        BOF3_MODPACKS_ROOT=str(root),
        BOF3_STUDIO_MODS=str(TOOLS),
        BOF3_STUDIO_PYTHON=sys.executable,
        BOF3_STUDIO_TAB=tab,
    )
    return subprocess.run([binary], cwd=TOOLS, env=env, check=False).returncode


def install(binary, root):
    """Refresh only this project's managed files, keeping the previous binary until copied."""
    if not sys.platform.startswith("linux"):
        raise OSError("Project-local desktop shortcuts require Linux")
    binary = binary.expanduser().resolve()
    root = root.expanduser().resolve()
    if not binary.is_file() or not os.access(binary, os.X_OK):
        raise OSError(f"Missing executable editor {binary}. Try --build --install.")
    if not root.is_dir():
        raise NotADirectoryError(
            f"Choose an existing Studio project directory ({root})"
        )
    folder = root / "desktop"
    if folder.is_symlink() or (folder.exists() and not folder.is_dir()):
        raise OSError("Use a local desktop directory")
    folder.mkdir(mode=0o700, exist_ok=True)
    resources = (
        "studio.svg",
        "run-studio",
        "Studio.desktop",
        "run-play",
        "Play.desktop",
    )
    names = (APP, ".tools", ".python", *resources)
    managed = (folder / ".tools").is_file()
    for name in names:
        path = folder / name
        if path.is_symlink() or (path.exists() and (not managed or not path.is_file())):
            raise OSError(f"Unexpected desktop entry {name}")
    with TemporaryDirectory(dir=folder) as temp:
        stage = Path(temp)
        shutil.copyfile(binary, stage / APP)
        (stage / APP).chmod(0o700)
        (stage / ".tools").write_text(os.path.relpath(TOOLS, folder), encoding="utf-8")
        (stage / ".tools").chmod(0o600)
        # A graphical launch can inherit a different Python from the shell
        # that installed the editor. Keep the venv entry point unresolved.
        (stage / ".python").write_text(
            os.path.relpath(sys.executable, folder), encoding="utf-8"
        )
        (stage / ".python").chmod(0o600)
        for name in resources:
            source = "run-studio" if name == "run-play" else name
            shutil.copyfile(NATIVE / "desktop" / source, stage / name)
            (stage / name).chmod(0o600 if name.endswith(".svg") else 0o700)
        for name in names:
            (stage / name).replace(folder / name)
    return folder / "run-studio"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=studio_root())
    parser.add_argument("--tab", choices=TABS, type=str.lower, default="textures")
    parser.add_argument(
        "--install",
        action="store_true",
        help="Install the Linux editor in the selected project and exit",
    )
    app = parser.add_mutually_exclusive_group()
    app.add_argument("--binary", type=Path, help="Run an existing Studio executable")
    app.add_argument(
        "--build", action="store_true", help="Build the locked release before launch"
    )
    args = parser.parse_args()
    try:
        binary = args.binary or executable(args.build)
        if args.install:
            print(install(binary, args.root))
            return
        raise SystemExit(launch(binary, args.root, args.tab))
    except (OSError, subprocess.CalledProcessError) as err:
        parser.error(str(err))


if __name__ == "__main__":
    main()
