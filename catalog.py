# SPDX-License-Identifier: LicenseRef-MITNC-1.0
"""Transport-agnostic mod packer, catalog generator, and catalog validator.

Supports hosting unified base version 1 Enhanced catalogs on GitHub Releases,
generic HTTPS, SFTP (no embedded passwords), loopback HTTP (local testing),
and local folders or file:// URIs.
"""

from __future__ import annotations

import argparse
import hashlib
import re
import sys
import tomllib
import zipfile
from pathlib import Path, PurePosixPath
from urllib.parse import urlparse

from pack_writer import iter_packs, write_pack

MAX_PACK_BYTES = 256 * 1024 * 1024
PACK_ID_RE = re.compile(r"^[a-z0-9]+(?:-[a-z0-9]+)*$")
SHA256_RE = re.compile(r"^[0-9a-f]{64}$")
LOOPBACK_HOSTS = {"127.0.0.1", "localhost", "::1"}


def _toml_string(value: str) -> str:
    escaped = value.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n")
    return f'"{escaped}"'


def _has_traversal(path: str) -> bool:
    lower = path.lower()
    return (
        ".." in path
        or "%2e" in lower
        or "%2f" in lower
        or "%5c" in lower
        or "%00" in lower
    )


def is_valid_catalog_url(url: str, *, allow_relative: bool = True) -> bool:
    """Validate a pack URL across HTTPS, loopback HTTP, SFTP, file://, or relative paths."""
    if not url or any(ord(ch) < 0x21 or ord(ch) > 0x7E or ch == "\\" for ch in url):
        return False
    if "://" not in url:
        return (
            allow_relative
            and not _has_traversal(url)
            and "#" not in url
            and "?" not in url
        )
    parsed = urlparse(url)
    if parsed.fragment or _has_traversal(parsed.path):
        return False
    scheme = parsed.scheme.lower()
    if scheme == "https":
        return (
            bool(parsed.hostname)
            and parsed.username is None
            and parsed.password is None
        )
    if scheme == "http":
        return (
            parsed.hostname in LOOPBACK_HOSTS
            and parsed.username is None
            and parsed.password is None
        )
    if scheme == "sftp":
        return bool(parsed.hostname) and parsed.password is None and not parsed.query
    if scheme == "file":
        return parsed.path.startswith("/") and len(parsed.path) > 1 and not parsed.query
    return False


def _validate_manifest(manifest: dict) -> str:
    has_schema = "schema" in manifest
    has_api_version = "api_version" in manifest
    if not has_schema and not has_api_version:
        raise ValueError("mod.toml must declare schema = 1 (or api_version = 1)")
    if has_schema and (type(manifest["schema"]) is not int or manifest["schema"] != 1):
        raise ValueError("mod.toml schema must be integer 1")
    if has_api_version and (
        type(manifest["api_version"]) is not int or manifest["api_version"] != 1
    ):
        raise ValueError("mod.toml api_version must be integer 1")
    pack_id = manifest.get("id")
    if not isinstance(pack_id, str) or not PACK_ID_RE.fullmatch(pack_id):
        raise ValueError(f"invalid pack id: {pack_id!r}")
    name = manifest.get("name")
    if not isinstance(name, str) or not name.strip():
        raise ValueError(f"pack {pack_id} is missing a valid name")
    return pack_id


def pack_directory(source_dir: Path, output: Path) -> Path:
    """Deterministically pack a mod source directory into a .zip archive."""
    manifest_path = source_dir / "mod.toml"
    if not manifest_path.is_file():
        raise ValueError(f"missing mod.toml in {source_dir}")
    manifest = tomllib.loads(manifest_path.read_text(encoding="utf-8"))
    _validate_manifest(manifest)

    entries: dict[str, bytes] = {}
    total = 0
    for item in sorted(source_dir.rglob("*")):
        if not item.is_file() or item.is_symlink():
            continue
        rel = item.relative_to(source_dir).as_posix()
        pure = PurePosixPath(rel)
        if pure.is_absolute() or ".." in pure.parts:
            raise ValueError(f"unsafe path in {source_dir}: {rel}")
        data = item.read_bytes()
        total += len(data)
        if total > MAX_PACK_BYTES:
            raise ValueError(f"pack exceeds {MAX_PACK_BYTES} byte limit")
        entries[rel] = data

    output.parent.mkdir(parents=True, exist_ok=True)
    write_pack(output, entries)
    return output


def _read_pack_metadata(path: Path) -> dict:
    size = path.stat().st_size
    if size <= 0 or size > MAX_PACK_BYTES:
        raise ValueError(f"{path.name}: size {size} is out of bounds")
    raw = path.read_bytes()
    digest = hashlib.sha256(raw).hexdigest()
    with zipfile.ZipFile(path) as archive:
        manifest = tomllib.loads(archive.read("mod.toml").decode("utf-8"))
    pack_id = _validate_manifest(manifest)
    entry: dict[str, object] = {
        "id": pack_id,
        "name": str(manifest["name"]),
        "filename": path.name,
        "sha256": digest,
        "bytes": size,
    }
    for key in ("description", "version", "category", "min_engine_version"):
        value = manifest.get(key)
        if isinstance(value, str) and value:
            entry[key] = value
    if manifest.get("default_enabled") is True:
        entry["default_enabled"] = True
    if manifest.get("movie") is True or entry.get("category") == "movie":
        entry["restart_required"] = True
    return entry


def _format_pack_entry(meta: dict, url: str) -> list[str]:
    lines = [
        "",
        "[[packs]]",
        f"id = {_toml_string(str(meta['id']))}",
        f"name = {_toml_string(str(meta['name']))}",
    ]
    lines.extend(
        f"{key} = {_toml_string(str(meta[key]))}"
        for key in ("description", "version", "category", "min_engine_version")
        if key in meta
    )
    lines.append("schema = 1")
    if meta.get("default_enabled") is True:
        lines.append("default_enabled = true")
    if meta.get("restart_required") is True:
        lines.append("restart_required = true")
    lines.extend(
        [
            f"url = {_toml_string(url)}",
            f"sha256 = {_toml_string(str(meta['sha256']))}",
            f"bytes = {int(meta['bytes'])}",
        ]
    )
    return lines


def _resolve_base_url(base_url: str | None, relative: bool) -> str | None:
    if relative and base_url:
        raise ValueError("use either --base-url or --relative, not both")
    if not base_url:
        return None
    if not base_url.endswith("/"):
        base_url = base_url + "/"
    if not is_valid_catalog_url(base_url + "check.zip", allow_relative=False):
        raise ValueError(f"unsupported or unsafe base URL: {base_url}")
    return base_url


def _collect_pack_lines(packs_dir: Path, resolved_base: str | None) -> list[str]:
    archives = iter_packs(packs_dir)
    if not archives:
        raise ValueError(f"no .zip or .pk4 files found in {packs_dir}")
    lines = ["schema = 1", "version = 1"]
    seen_ids: set[str] = set()
    for archive in archives:
        meta = _read_pack_metadata(archive)
        pack_id = str(meta["id"])
        if pack_id in seen_ids:
            raise ValueError(f"duplicate pack id: {pack_id}")
        seen_ids.add(pack_id)
        url = (
            str(meta["filename"])
            if resolved_base is None
            else f"{resolved_base}{meta['filename']}"
        )
        lines.extend(_format_pack_entry(meta, url))
    return lines


def generate_catalog(
    packs_dir: Path,
    *,
    base_url: str | None = None,
    relative: bool = False,
) -> str:
    """Build unified schema 1 catalog.toml text for every .zip or legacy .pk4 in packs_dir."""
    resolved_base = _resolve_base_url(base_url, relative)
    return "\n".join(_collect_pack_lines(packs_dir, resolved_base)) + "\n"


def validate_catalog(catalog_path: Path, packs_dir: Path | None = None) -> list[str]:
    """Validate a catalog.toml document and optionally verify local pack digests."""
    errors: list[str] = []
    data = tomllib.loads(catalog_path.read_text(encoding="utf-8"))
    has_schema = "schema" in data
    has_version = "version" in data
    if (
        (not has_schema and not has_version)
        or (has_schema and data["schema"] != 1)
        or (has_version and data["version"] != 1)
    ):
        errors.append("catalog must declare schema = 1 and/or version = 1")
    packs = data.get("packs")
    if not isinstance(packs, list) or not packs:
        errors.append("catalog must contain a non-empty [[packs]] array")
        return errors

    seen: set[str] = set()
    for idx, entry in enumerate(packs):
        if not isinstance(entry, dict):
            errors.append(f"packs[{idx}] is not a table")
            continue
        pack_id = entry.get("id")
        if not isinstance(pack_id, str) or not PACK_ID_RE.fullmatch(pack_id):
            errors.append(f"packs[{idx}] has invalid id {pack_id!r}")
            continue
        if pack_id in seen:
            errors.append(f"duplicate pack id: {pack_id}")
        seen.add(pack_id)
        url = entry.get("url")
        if not isinstance(url, str) or not is_valid_catalog_url(url):
            errors.append(f"{pack_id}: invalid or disallowed url {url!r}")
        sha = entry.get("sha256")
        if not isinstance(sha, str) or not SHA256_RE.fullmatch(sha):
            errors.append(f"{pack_id}: invalid sha256 digest")
        size = entry.get("bytes")
        if type(size) is not int or size <= 0 or size > MAX_PACK_BYTES:
            errors.append(f"{pack_id}: invalid byte size {size!r}")
        if "default_enabled" in entry and not isinstance(
            entry["default_enabled"], bool
        ):
            errors.append(f"{pack_id}: default_enabled must be a boolean")
        if packs_dir is not None and isinstance(url, str) and "://" not in url:
            candidate = packs_dir / url
            if not candidate.is_file():
                errors.append(f"{pack_id}: missing archive {candidate}")
            else:
                raw = candidate.read_bytes()
                if len(raw) != size:
                    errors.append(f"{pack_id}: size mismatch ({len(raw)} != {size})")
                if hashlib.sha256(raw).hexdigest() != sha:
                    errors.append(f"{pack_id}: sha256 mismatch")
    return errors


def _build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)

    p_pack = sub.add_parser("pack", help="Pack a mod source directory into a .zip")
    p_pack.add_argument("source_dir", type=Path)
    p_pack.add_argument("output", type=Path)

    p_gen = sub.add_parser(
        "generate", help="Generate catalog.toml from .zip or legacy .pk4 packs"
    )
    p_gen.add_argument("packs_dir", type=Path)
    group = p_gen.add_mutually_exclusive_group()
    group.add_argument(
        "--base-url", help="Base URI (https://, sftp://, file://, loopback http://)"
    )
    group.add_argument(
        "--relative", action="store_true", help="Emit relative pack filenames"
    )
    p_gen.add_argument(
        "--output", type=Path, help="Output catalog.toml path (default: stdout)"
    )

    p_val = sub.add_parser("validate", help="Validate a catalog.toml file")
    p_val.add_argument("catalog", type=Path)
    p_val.add_argument(
        "--packs-dir", type=Path, help="Verify relative pack files in this folder"
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    args = _build_parser().parse_args(argv)
    if args.command == "pack":
        out = pack_directory(args.source_dir, args.output)
        print(out)
        return 0
    if args.command == "generate":
        text = generate_catalog(
            args.packs_dir, base_url=args.base_url, relative=args.relative
        )
        if args.output is not None:
            args.output.parent.mkdir(parents=True, exist_ok=True)
            args.output.write_text(text, encoding="utf-8")
            print(args.output)
        else:
            sys.stdout.write(text)
        return 0
    errors = validate_catalog(args.catalog, packs_dir=args.packs_dir)
    if errors:
        for err in errors:
            print(err, file=sys.stderr)
        return 1
    print(f"OK: {args.catalog}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
