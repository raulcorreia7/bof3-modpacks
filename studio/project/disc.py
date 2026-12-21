"""Import the game's extracted files into a read-only Studio source catalog."""

import argparse
import hashlib
import json
import re
import shutil
import tempfile
from pathlib import Path

from ..paths import studio_root
from . import regroup

SOURCE = re.compile(
    r"BIN/[A-Z0-9_]+/[A-Z0-9_]+\.(?:EMI|STR)|LOGO/(?:CAPCOM30\.STR|LOGO\.EXE)|SLUS_004\.22|SYSTEM\.CNF"
)
MARKER = ".studio-disc.json"


def _files(tree):
    for pattern in ("BIN/*/*", "LOGO/*", "SLUS_004.22", "SYSTEM.CNF"):
        for path in sorted(tree.glob(pattern)):
            name = path.relative_to(tree).as_posix()
            if not SOURCE.fullmatch(name):
                continue
            if path.resolve(strict=True) != path or not path.is_file():
                raise ValueError(f"Expected a local disc file for {name}")
            yield name, path


def _digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def _inspect(dest):
    if dest.is_symlink():
        raise ValueError("The disc directory must be local")
    if not dest.exists():
        return {}
    marker = dest / MARKER
    if marker.is_symlink() or not marker.is_file():
        raise ValueError(f"Unmanaged disc folder at {dest}")
    hashes = json.loads(marker.read_bytes())
    # Never discard untracked files or local edits in a previous import.
    for path in dest.rglob("*"):
        name = path.relative_to(dest).as_posix()
        if path.is_symlink() or not (
            path.is_dir() or name == MARKER or hashes.get(name) == _digest(path)
        ):
            raise ValueError(
                f"Preserve your local change in disc/{name} before refreshing"
            )
    return {key: value for key, value in hashes.items() if (dest / key).is_file()}


def install(root, tree=None):
    """Use a separate copy. Editing or deleting a source cannot affect the original."""
    root = root.resolve(strict=True)
    tree = (tree or root / "work/t1-extracted/disc").resolve(strict=True)
    dest = root / "disc"
    if tree.is_relative_to(dest) or dest.is_relative_to(tree):
        raise ValueError("Keep the Studio project separate from the extracted disc")
    files = dict(_files(tree))
    if "SLUS_004.22" not in files or not any(name.endswith(".EMI") for name in files):
        raise ValueError("Expected a USA disc with SLUS_004.22 and BIN/*/*.EMI")
    previous = _inspect(dest)
    hashes = {name: _digest(path) for name, path in files.items()}
    index = {
        "version": 1,
        "files": [
            {"path": name, "bytes": path.stat().st_size} for name, path in files.items()
        ],
    }
    raw = json.dumps(index, separators=(",", ":")).encode()
    hashes["index.json"] = hashlib.sha256(raw).hexdigest()
    if previous == hashes:
        return len(files)
    with tempfile.TemporaryDirectory(dir=root) as work:
        stage = Path(work)
        copy = stage / "disc"
        for name, path in files.items():
            output = copy / name
            output.parent.mkdir(exist_ok=True, parents=True)
            shutil.copyfile(path, output)
            if _digest(output) != hashes[name]:
                raise ValueError(f"Source changed while importing {name}")
        (copy / "index.json").write_bytes(raw)
        (copy / MARKER).write_text(json.dumps(hashes), encoding="utf-8")
        regroup.publish(root, stage, (dest,), ())
    return len(files)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", nargs="?", type=Path, default=studio_root())
    parser.add_argument("--tree", type=Path, help="Override work/t1-extracted/disc")
    args = parser.parse_args()
    try:
        count = install(args.root, args.tree)
    except (OSError, ValueError) as error:
        parser.error(str(error))
    print(f"Studio game files · {count:,} indexed")


if __name__ == "__main__":
    main()
