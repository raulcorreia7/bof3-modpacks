"""Portable identity and source metadata shared by Studio and the build pipeline."""

import json
import os
import re
import tempfile
import uuid
from pathlib import Path, PurePosixPath

FILE = "studio.json"


def name_for(name):
    if (
        not isinstance(name, str)
        or not name.strip()
        or len(name) > 96
        or not name.isprintable()
        or any(c in name for c in "/\\")
    ):
        raise ValueError("Choose a project name of 1–96 characters without slashes")
    return name.strip()


def initial(name):
    return {
        "version": 1,
        "id": uuid.uuid4().hex,
        "name": name_for(name),
        "game": "bof3",
    }


def _is_digest(value):
    return isinstance(value, str) and re.fullmatch("[0-9a-f]{64}", value) is not None


def _source(record):
    if not isinstance(record, dict) or not record:
        raise ValueError("Expected project source metadata")
    path = record.get("path")
    if (
        not isinstance(path, str)
        or "\\" in path
        or ":" in path
        or not path.isprintable()
    ):
        raise ValueError("Expected a project-relative disc path")
    parts = PurePosixPath(path).parts
    if record.get("kind") == "image":
        if (
            len(parts) != 2
            or parts[0] != "input"
            or parts[1] in (".", "..")
            or path != "/".join(parts)
        ):
            raise ValueError("Disc images must be stored under input/")
        if "inputSha256" in record and not _is_digest(record["inputSha256"]):
            raise ValueError("Invalid input checksum")
    elif record.get("kind") != "tree" or path != "disc":
        raise ValueError("Unknown disc source")
    if type(record.get("files")) is not int or record["files"] < 1:
        raise ValueError("Missing source file count")
    if not _is_digest(record.get("sha256")):
        raise ValueError("Missing source checksum")


def validate(data):
    if (
        not isinstance(data, dict)
        or type(data.get("version")) is not int
        or data["version"] != 1
    ):
        raise ValueError("Unsupported Studio project version")
    project_id = data.get("id")
    if (
        data.get("game") != "bof3"
        or not isinstance(project_id, str)
        or not re.fullmatch("[0-9a-f]{32}", project_id)
    ):
        raise ValueError("Unknown game or project identifier")
    name_for(data.get("name"))
    if "source" in data:
        _source(data["source"])
    return data


def load(root):
    path = Path(root) / FILE
    if path.is_symlink():
        raise ValueError("Choose a local Studio project")
    if not path.exists():
        return None
    if not path.is_file() or path.stat().st_size > 65536:
        raise ValueError("Expected a small Studio project manifest")
    return validate(json.loads(path.read_bytes()))


def save(root, data):
    raw = json.dumps(validate(data), ensure_ascii=False, indent=2) + "\n"
    dest = root / FILE
    if dest.is_symlink():
        raise ValueError("Choose a local Studio project")
    with tempfile.NamedTemporaryFile(
        dir=root, mode="w", encoding="utf-8", delete=False
    ) as handle:
        temp = Path(handle.name)
        try:
            handle.write(raw)
            handle.close()
            os.replace(temp, dest)
        finally:
            temp.unlink(missing_ok=True)
