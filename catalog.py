"""Write the Enhanced store catalog for a directory of built PK4s."""

import argparse
import hashlib
import io
import json
import re
import sys
import tomllib
import zipfile
from pathlib import Path

RELEASE_URL = "https://github.com/raulcorreia7/bof3-mods/releases/download"
PACK_ID = re.compile(r"[a-z0-9]+(?:-[a-z0-9]+)*")
RELEASE_TAG = re.compile(r"[a-zA-Z0-9][a-zA-Z0-9_.-]*")
TEXT_FIELDS = ("id", "name", "description")


def read_pack(path: Path) -> tuple[dict[str, str], bytes]:
    """Read the display fields and the exact archive bytes to publish."""
    data = path.read_bytes()
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        if archive.namelist().count("mod.toml") != 1:
            raise ValueError("expected exactly one root mod.toml")
        manifest = tomllib.loads(archive.read("mod.toml").decode("utf-8"))
    fields: dict[str, str] = {}
    for key in TEXT_FIELDS:
        value = manifest.get(key)
        if (
            not isinstance(value, str)
            or not value.isprintable()
            or not 1 <= len(value.encode("utf-8")) <= 128
        ):
            raise ValueError(f"{key} must contain 1–128 printable UTF-8 bytes")
        fields[key] = value
    pack_id = fields["id"]
    if not PACK_ID.fullmatch(pack_id) or path.name != f"bof3-{pack_id}.pk4":
        raise ValueError("expected a lowercase hyphenated id matching bof3-<id>.pk4")
    return fields, data


def render(directory: Path, tag: str) -> str:
    """Return the version 1 catalog, ordered by archive filename."""
    if not RELEASE_TAG.fullmatch(tag):
        raise ValueError(
            "expected a release tag with letters, digits, dots, underscores or hyphens"
        )
    paths = sorted(directory.glob("*.pk4"))
    if not paths:
        raise ValueError(f"no PK4s in {directory}")
    lines = ["version = 1"]
    listed = 0
    for path in paths:
        try:
            # The languages and themes bundles ship with Enhanced; they are
            # not selectable store packs, so they stay out of the catalog.
            # Malformed archives fall through to read_pack for its errors.
            with zipfile.ZipFile(path) as archive:
                bundle = False
                if archive.namelist().count("mod.toml") == 1:
                    manifest = tomllib.loads(archive.read("mod.toml").decode("utf-8"))
                    bundle = "languages" in manifest or "themes" in manifest
            if bundle:
                continue
            fields, data = read_pack(path)
        except (OSError, ValueError, zipfile.BadZipFile) as error:
            raise ValueError(f"{path}: {error}") from error
        listed += 1
        fields["url"] = f"{RELEASE_URL}/{tag}/{path.name}"
        fields["sha256"] = hashlib.sha256(data).hexdigest()
        lines.extend(("", "[[packs]]"))
        lines.extend(
            f"{key} = {json.dumps(value, ensure_ascii=False)}"
            for key, value in fields.items()
        )
        lines.append(f"bytes = {len(data)}")
    if not listed:
        raise ValueError(f"no PK4s in {directory}")
    return "\n".join(lines) + "\n"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "directory", type=Path, help="directory containing the built PK4s"
    )
    parser.add_argument("tag", help="mod release tag for the download URLs")
    args = parser.parse_args()
    try:
        output = render(args.directory, args.tag)
    except ValueError as error:
        parser.error(str(error))
    sys.stdout.buffer.write(output.encode("utf-8"))


if __name__ == "__main__":
    main()
