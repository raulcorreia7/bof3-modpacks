"""Package an optional user-supplied 60fps opening movie into an Enhanced PK4 pack.

Video binaries are never committed to this repository or bundled in release
archives. Supply your own encoded MPEG-1 stream (`opening-720.mpg`,
`opening-1080.mpg`, or `opening-1440.mpg`) to build a SHA-256-verified optional
pack and print its matching `catalog.toml` entry.
"""

from __future__ import annotations

import argparse
import hashlib
from pathlib import Path

from pack_writer import write_pack

MAX_PACK_BYTES = 256 * 1024 * 1024
ALLOWED_TIERS = {
    "720": "media/movies/opening-720.mpg",
    "1080": "media/movies/opening-1080.mpg",
    "1440": "media/movies/opening-1440.mpg",
}


def build_opening_pack(
    sources: dict[str, Path],
    output: Path,
    *,
    pack_id: str = "opening-60fps",
    name: str = "Opening Movie 60fps",
    version: str = "1.0.0",
    description: str = "Optional 60fps MPEG-1 opening movie pack.",
) -> tuple[Path, str, int]:
    """Write a deterministic standalone movie PK4 and return `(path, sha256, bytes)`."""
    if not sources:
        raise ValueError("Provide at least one opening movie stream (720, 1080, or 1440)")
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
        f'id = "{pack_id}"\n'
        f'name = "{name}"\n'
        f'version = "{version}"\n'
        'category = "movie"\n'
        f'description = "{description}"\n'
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


def format_catalog_entry(
    *,
    pack_id: str,
    name: str,
    version: str,
    description: str,
    url: str,
    sha256: str,
    size_bytes: int,
) -> str:
    return (
        "[[packs]]\n"
        f'id = "{pack_id}"\n'
        f'name = "{name}"\n'
        f'description = "{description}"\n'
        f'version = "{version}"\n'
        'category = "movie"\n'
        "schema = 1\n"
        "restart_required = true\n"
        f'url = "{url}"\n'
        f'sha256 = "{sha256}"\n'
        f"bytes = {size_bytes}\n"
    )


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="Output .pk4 path")
    parser.add_argument("--mpg-720", type=Path, help="Path to opening-720.mpg")
    parser.add_argument("--mpg-1080", type=Path, help="Path to opening-1080.mpg")
    parser.add_argument("--mpg-1440", type=Path, help="Path to opening-1440.mpg")
    parser.add_argument("--id", dest="pack_id", default="opening-60fps")
    parser.add_argument("--name", default="Opening Movie 60fps")
    parser.add_argument("--version", default="1.0.0")
    parser.add_argument(
        "--url",
        default="https://github.com/raulcorreia7/bof3-mods/releases/download/opening-60fps/opening-60fps.pk4",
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
    path, digest, size_bytes = build_opening_pack(
        sources,
        args.output,
        pack_id=args.pack_id,
        name=args.name,
        version=args.version,
    )
    print(f"Wrote {path} ({size_bytes} bytes)")
    print(
        format_catalog_entry(
            pack_id=args.pack_id,
            name=args.name,
            version=args.version,
            description="Optional 60fps MPEG-1 opening movie pack.",
            url=args.url,
            sha256=digest,
            size_bytes=size_bytes,
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
