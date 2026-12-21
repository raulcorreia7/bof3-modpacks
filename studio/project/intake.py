"""Install an explicitly selected source into a new, movable Studio project."""

import hashlib
import json
import os
import re
import shutil
import subprocess
import tempfile
from pathlib import Path

from .. import paths
from . import disc as catalog
from . import regroup

FILE = re.compile(r'\s*FILE\s+(?:"([^"]+)"|([^"\s]+))(?:\s+\S+)?\s*', re.IGNORECASE)


def _local(path: Path) -> Path:
    original = path.expanduser().absolute()
    resolved = original.resolve(strict=True)
    if resolved != Path(os.path.abspath(original)):
        raise ValueError(f"Choose a local path without links for {path.name}")
    return resolved


def tree_stamp(disc: Path) -> str:
    """Verify all catalog bytes, then fingerprint their paths and content hashes."""
    folder = _local(disc)
    marker = folder / catalog.MARKER
    if marker.is_symlink() or not marker.is_file():
        raise ValueError("Missing Studio disc manifest")
    recorded = json.loads(marker.read_bytes())
    if (
        not isinstance(recorded, dict)
        or "index.json" not in recorded
        or "SLUS_004.22" not in recorded
        or not any(name.endswith(".EMI") for name in recorded)
        or any(
            name != "index.json" and not catalog.SOURCE.fullmatch(name)
            for name in recorded
        )
        or catalog._inspect(folder) != recorded
    ):
        raise ValueError("Invalid or incomplete Studio disc manifest")
    return _fingerprint(recorded)


def _fingerprint(recorded: dict) -> str:
    data = json.dumps(recorded, sort_keys=True, separators=(",", ":")).encode()
    return hashlib.sha256(data).hexdigest()


def input_stamp(folder: Path) -> str:
    """Bind the normalized cue and all local tracks, including separate CD audio."""
    folder = _local(folder)
    hashes = {}
    for path in folder.rglob("*"):
        if path.is_symlink() or not (path.is_dir() or path.is_file()):
            raise ValueError(f"Expected a local input file: {path.name}")
        if path.is_file():
            hashes[path.relative_to(folder).as_posix()] = catalog._digest(path)
    return _fingerprint(hashes)


def _cue(source: Path, target: Path) -> None:
    """Copy each FILE once and retain only relative paths in the local sheet."""
    lines = source.read_bytes().decode("utf-8-sig").splitlines(keepends=True)
    copied = set()
    for i, line in enumerate(lines):
        fields = line.split(maxsplit=1)
        if not fields or fields[0].upper() != "FILE":
            continue
        match = FILE.fullmatch(line)
        if not match:
            raise ValueError("Malformed CUE FILE entry")
        name = (match[1] or match[2]).replace("\\", "/")
        track = Path(name)
        if (
            not track.parts
            or track.is_absolute()
            or ".." in track.parts
            or ":" in name
            or not name.isprintable()
            or track == Path(source.name)
        ):
            raise ValueError(
                "CUE tracks must be local files inside the sheet directory"
            )
        if track not in copied:
            original = _local(source.parent / track)
            if not original.is_file():
                raise ValueError(f"Missing CUE track {name}")
            local = target.parent / track
            local.parent.mkdir(exist_ok=True, parents=True)
            shutil.copyfile(original, local)
            copied.add(track)
        start, end = match.span(1 if match[1] else 2)
        lines[i] = line[:start] + track.as_posix() + line[end:]
    if not copied:
        raise ValueError("Expected at least one FILE in the CUE sheet")
    target.write_bytes("".join(lines).encode("utf-8"))


def _extract(stage: Path, image: Path, tool) -> Path:
    executable = paths.bof3_tool(tool)
    if not executable:
        raise ValueError("Provide the public bof3 CLI with --tool to import an image")
    tree = stage / "extracted"
    result = subprocess.run(
        [executable, "disc", "extract", "--input", image, "--output", tree, "--quiet"],
        capture_output=True,
        text=True,
        check=False,
    )
    if result.returncode:
        raise ValueError(
            f"Disc extraction failed for {image.name}. {result.stderr.strip()}"
        )
    return tree


def install(root: Path, source: Path, *, tool=None) -> dict:
    """Stage input and the normalized disc together, leaving existing drafts intact."""
    root = _local(root)
    source = _local(source)
    for name in ("input", "disc"):
        folder = root / name
        if folder.is_symlink() or folder.exists():
            raise FileExistsError(f"Refusing to overwrite the project's {name} folder")
    if source.is_dir() and root.is_relative_to(source):
        raise ValueError("Keep the Studio project outside the extracted source tree")
    with tempfile.TemporaryDirectory(dir=root) as work:
        stage = Path(work)
        moves = []
        if source.is_dir():
            kind, relative, tree = "tree", "disc", source
        else:
            suffix = source.suffix.lower()
            if not source.is_file() or suffix not in (".cue", ".bin", ".iso"):
                raise ValueError("Choose a CUE, BIN, ISO or extracted disc folder")
            if (
                not source.name.isprintable()
                or "\\" in source.name
                or ":" in source.name
            ):
                raise ValueError("Choose a portable image filename")
            kind, relative = "image", f"input/{source.name}"
            image = stage / relative
            image.parent.mkdir()
            if suffix == ".cue":
                _cue(source, image)
            else:
                shutil.copyfile(source, image)
            tree = _extract(stage, image, tool)
            moves.append((image.parent, root / "input"))
        count = catalog.install(stage, tree)
        stamp = tree_stamp(stage / "disc")
        record = {"kind": kind, "path": relative, "files": count, "sha256": stamp}
        if kind == "image":
            record["inputSha256"] = input_stamp(stage / "input")
        moves.append((stage / "disc", root / "disc"))
        regroup.publish(root, stage, (), moves)
    return record
