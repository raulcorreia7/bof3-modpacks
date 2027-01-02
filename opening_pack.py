# SPDX-License-Identifier: LicenseRef-MITNC-1.0
"""Package an optional user-supplied 60fps opening movie into an Enhanced ZIP pack.

Video binaries are never committed to this repository or bundled in release
archives. Supply your own encoded MPEG-1 stream (`opening-720.mpg`,
`opening-1080.mpg`, or `opening-1440.mpg`) to build a SHA-256-verified optional
pack and print its matching `catalog.toml` entry.
"""

from __future__ import annotations

import argparse
import hashlib
import shutil
import subprocess
import tempfile
from dataclasses import dataclass
from pathlib import Path

from pack_writer import write_pack

MAX_PACK_BYTES = 256 * 1024 * 1024
ALLOWED_TIERS = {
    "720": "media/movies/opening-720.mpg",
    "1080": "media/movies/opening-1080.mpg",
    "1440": "media/movies/opening-1440.mpg",
}


@dataclass(frozen=True)
class OpeningPackSpec:
    pack_id: str = "opening-60fps"
    name: str = "Opening Movie 60fps"
    version: str = "1.0.0"
    description: str = "Optional 60fps MPEG-1 opening movie pack."


@dataclass(frozen=True)
class CatalogEntryMeta:
    spec: OpeningPackSpec
    url: str
    sha256: str
    size_bytes: int


def build_opening_pack(
    sources: dict[str, Path],
    output: Path,
    spec: OpeningPackSpec = OpeningPackSpec(),
) -> tuple[Path, str, int]:
    """Write a deterministic standalone movie ZIP and return `(path, sha256, bytes)`."""
    if not sources:
        raise ValueError(
            "Provide at least one opening movie stream (720, 1080, or 1440)"
        )
    entries: dict[str, bytes] = {}
    total = 0
    for tier, source in sorted(sources.items()):
        if tier not in ALLOWED_TIERS:
            raise ValueError(f"Unsupported opening tier: {tier}")
        data = source.read_bytes()
        if not data:
            raise ValueError(f"Movie stream is empty: {source}")
        total += len(data)
        if total > MAX_PACK_BYTES:
            raise ValueError(f"Opening movie pack exceeds {MAX_PACK_BYTES} byte limit")
        entries[ALLOWED_TIERS[tier]] = data

    manifest = (
        "schema = 1\n"
        f'id = "{spec.pack_id}"\n'
        f'name = "{spec.name}"\n'
        f'version = "{spec.version}"\n'
        'author = "BOF3"\n'
        'category = "movie"\n'
        f'description = "{spec.description}"\n'
        "movie = true\n"
    )
    entries["mod.toml"] = manifest.encode("utf-8")
    output.parent.mkdir(parents=True, exist_ok=True)
    write_pack(output, entries)
    payload = output.read_bytes()
    if len(payload) > MAX_PACK_BYTES:
        output.unlink(missing_ok=True)
        raise ValueError(f"Archive exceeds {MAX_PACK_BYTES} byte limit")
    digest = hashlib.sha256(payload).hexdigest()
    return output, digest, len(payload)


def format_catalog_entry(meta: CatalogEntryMeta) -> str:
    return (
        "[[packs]]\n"
        f'id = "{meta.spec.pack_id}"\n'
        f'name = "{meta.spec.name}"\n'
        f'description = "{meta.spec.description}"\n'
        f'version = "{meta.spec.version}"\n'
        'category = "movie"\n'
        "schema = 1\n"
        "restart_required = true\n"
        f'url = "{meta.url}"\n'
        f'sha256 = "{meta.sha256}"\n'
        f"bytes = {meta.size_bytes}\n"
    )


def _transcode_to_mpg(source: Path, dest: Path, tier: str) -> None:
    ffmpeg = shutil.which("ffmpeg")
    if ffmpeg is None:
        raise RuntimeError(
            "ffmpeg is required to transcode non-MPEG-1 video inputs to 60fps MPEG-1"
        )
    height = int(tier)
    cmd = [
        ffmpeg,
        "-y",
        "-i",
        str(source),
        "-vf",
        f"fps=60,scale=-2:{height}",
        "-c:v",
        "mpeg1video",
        "-q:v",
        "2",
        "-an",
        str(dest),
    ]
    proc = subprocess.run(cmd, check=False)
    if proc.returncode != 0:
        raise RuntimeError(f"ffmpeg failed with exit code {proc.returncode}")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="Output .zip path (or legacy .pk4)")
    parser.add_argument(
        "--input",
        dest="input_video",
        type=Path,
        help="Single input video (.mpg used directly; other formats transcoded via ffmpeg)",
    )
    parser.add_argument(
        "--tier",
        choices=tuple(ALLOWED_TIERS),
        default="1080",
        help="Target tier for --input (default: 1080)",
    )
    parser.add_argument("--mpg-720", type=Path, help="Path to opening-720.mpg")
    parser.add_argument("--mpg-1080", type=Path, help="Path to opening-1080.mpg")
    parser.add_argument("--mpg-1440", type=Path, help="Path to opening-1440.mpg")
    parser.add_argument("--id", dest="pack_id", default="opening-60fps")
    parser.add_argument("--name", default="Opening Movie 60fps")
    parser.add_argument("--version", default="1.0.0")
    parser.add_argument(
        "--url",
        default="https://github.com/raulcorreia7/bof3-mods/releases/download/opening-60fps/opening-60fps.zip",
        help="Published HTTPS release URL to print in the catalog snippet",
    )
    args = parser.parse_args(argv)
    sources: dict[str, Path] = {}
    if args.mpg_720:
        sources["720"] = args.mpg_720
    if args.mpg_1080:
        sources["1080"] = args.mpg_1080
    if args.mpg_1440:
        sources["1440"] = args.mpg_1440

    temp_dir: tempfile.TemporaryDirectory[str] | None = None
    try:
        if args.input_video is not None:
            if not args.input_video.is_file():
                raise FileNotFoundError(f"Input video not found: {args.input_video}")
            if args.input_video.suffix.lower() in {".mpg", ".mpeg"}:
                sources[args.tier] = args.input_video
            else:
                temp_dir = tempfile.TemporaryDirectory(prefix="opening-60fps-")
                transcoded = Path(temp_dir.name) / f"opening-{args.tier}.mpg"
                _transcode_to_mpg(args.input_video, transcoded, args.tier)
                sources[args.tier] = transcoded

        spec = OpeningPackSpec(
            pack_id=args.pack_id, name=args.name, version=args.version
        )
        path, digest, size_bytes = build_opening_pack(sources, args.output, spec)
    finally:
        if temp_dir is not None:
            temp_dir.cleanup()
    print(f"Wrote {path} ({size_bytes} bytes)")
    print(
        format_catalog_entry(
            CatalogEntryMeta(
                spec=spec, url=args.url, sha256=digest, size_bytes=size_bytes
            )
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
