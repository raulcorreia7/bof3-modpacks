"""Edition identifiers and descriptions shared by the launchers and editors."""

import json
from pathlib import Path

EDITION_INFO = {
    row["id"]: row
    for row in json.loads(
        Path(__file__).with_name("editions.json").read_text(encoding="utf-8")
    )
}
EDITIONS = tuple(EDITION_INFO)


def edition_root(root, edition):
    return root / "editions" / edition


def pack_path(root, edition, group, part=1):
    return edition_root(root, edition) / "packs" / f"{edition}-{group}-{part:02}.pk4"


def installed(root):
    return [
        e for e in EDITIONS if (edition_root(root, e) / "packs/catalog.json").is_file()
    ]
