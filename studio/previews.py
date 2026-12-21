"""Generate bounded headers for the private offline catalog and its playback proxy."""

import argparse
import base64
import csv
import gzip
import subprocess
import tempfile
from pathlib import Path

from .project import indexes

BLOCK = 256
# Decoders can consume these sources directly without a separate header.
DIRECT = {".png", ".wav", ".mkv"}
TEXT = {
    ".json",
    ".jsonl",
    ".cnf",
    ".h",
    ".fnt",
    ".bdf",
    ".txt",
    ".sha256",
    ".xml",
    ".obj",
    ".mtl",
}


def local(root, name):
    path = root / name
    resolved = path.resolve(strict=True)
    # Prepared BGM SoundFonts are aliases to the corresponding prepared bank.
    audio = root / "work/t2-prepared/audio"
    if (
        path.parent == audio / "music/BGM"
        and path.suffix == ".sf2"
        and path.is_symlink()
        and resolved.parent.parent == audio / "banks"
        and resolved.name == "bank.sf2"
    ):
        path = resolved
    if not path.is_relative_to(root / "work") or resolved != path:
        raise ValueError(f"Outside the extracted workspace: {name}")
    if not path.is_file():
        raise ValueError(f"Expected a regular asset: {name}")
    return path


def header(root, name):
    """Keep complete cell grids available offline without inflating unrelated previews."""
    ext = Path(name).suffix.lower()
    mesh = name.startswith("work/t2-prepared/meshes/") and name.endswith(
        (".layout.json", ".area.json")
    )
    limit = 3072 if ext in TEXT else 256
    if mesh:
        limit = 262144
    elif ext in {".gpl", ".clut"}:
        limit = 16384
    with local(root, name).open("rb") as file:
        data = file.read(limit)
    if mesh:
        return "gzip:" + base64.b64encode(gzip.compress(data, mtime=0)).decode("ascii")
    return base64.b64encode(data).decode("ascii")


def headers(root, target):
    """Lazy blocks keep the private header bytes out of both startup and HTTP."""
    out = target / "local-previews"
    if out.is_symlink():
        raise ValueError("Expected a private preview folder")
    out.mkdir(exist_ok=True, mode=0o700)

    def save(block, data):
        if not data:
            return
        indexes.write(out / f"{block}.json", data)

    buffer = {}
    block = 0
    with (root / "catalog/inventory.csv").open(newline="", encoding="utf-8") as source:
        for i, row in enumerate(csv.DictReader(source)):
            if i // BLOCK != block:
                save(block, buffer)
                buffer = {}
                block = i // BLOCK
            name = row["path"]
            ext = Path(name).suffix.lower()
            if not name or ext in DIRECT:
                continue
            buffer[name] = header(root, name)
    save(block, buffer)


def movie(source, output):
    # Chromium cannot play FFV1 in Matroska. Keep the lossless master unchanged.
    with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
        result = Path(tmp) / output.name
        subprocess.run(
            [
                "ffmpeg",
                "-nostdin",
                "-v",
                "error",
                "-f",
                "matroska",
                "-i",
                str(source),
                "-map_metadata",
                "-1",
                "-map",
                "0:v:0",
                "-map",
                "0:a:0?",
                "-c:v",
                "libvpx-vp9",
                "-threads",
                "2",
                "-crf",
                "16",
                "-b:v",
                "0",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "libopus",
                "-b:a",
                "128k",
                str(result),
            ],
            check=True,
        )
        result.replace(output)


def build(root, destination=None, *, include_headers=True):
    root = Path(root).resolve()
    target = destination or root / "catalog"
    if target.is_symlink() or (root / "catalog/inventory.csv").is_symlink():
        raise ValueError("Expected a local catalog")
    target.mkdir(exist_ok=True, parents=True)
    if include_headers:
        headers(root, target)
    name = "work/t2-prepared/fmv/capcom30.mkv"
    if (root / name).is_file():
        movie(local(root, name), target / "capcom30.webm")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--output", type=Path, help="Separate private preview folder")
    args = parser.parse_args()
    build(args.root, args.output)


if __name__ == "__main__":
    main()
