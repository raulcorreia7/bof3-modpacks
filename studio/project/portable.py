"""Portable Studio v1 source bundles and pre-ZIP browser backups."""

import base64
import gzip
import hashlib
import json
import re
import secrets
import shutil
import stat
import tempfile
import zlib
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZIP_STORED, BadZipFile, ZipFile

from ..verify import KEY
from .store import KINDS, TYPES

MANIFEST_LIMIT = 16 * 1024**2
LEGACY_LIMIT = 256 * 1024**2
OBJECT = re.compile(r"[a-f0-9]{64}\.[a-z0-9]{1,16}")


def require(condition, detail="Invalid Studio source bundle"):
    if not condition:
        raise ValueError(detail)


def filename(name):
    require(isinstance(name, str) and 0 < len(name) <= 1024 and name not in {".", ".."})
    require(
        not re.search(r"[/\\\x00-\x1f]|^[A-Za-z]:", name),
        "Expected a file name without a path",
    )
    name.encode("utf-8")
    return name


def unique(pairs):
    result = dict(pairs)
    require(len(pairs) == len(result), "Duplicate field in project metadata")
    return result


def metadata(raw):
    value = json.loads(raw.decode("utf-8"), object_pairs_hook=unique)
    require(
        isinstance(value, dict)
        and type(value.get("version")) is int
        and value["version"] == 1
    )
    if "name" in value:
        require(isinstance(value["name"], str) and len(value["name"]) <= 1024)
    return value


def annotations(row):
    """Preserve browser presentation fields without accepting arbitrary extra data."""
    result = {}
    if "name" in row:
        result["name"] = filename(row["name"])
    for key in ("note", "type"):
        if key in row:
            require(isinstance(row[key], str) and len(row[key]) <= 4096)
            result[key] = row[key]
    if "at" in row:
        require(type(row["at"]) is int and 0 <= row["at"] <= 8640000000000000)
        result["at"] = row["at"]
    return result


def validate(manifest):
    items = manifest.get("items")
    require(
        isinstance(items, list) and items,
        "Choose an editable Studio source ZIP",
    )
    ids = set()
    objects = {}
    for item in items:
        require(isinstance(item, dict))
        filename(item.get("name"))
        identity = item.get("id")
        require(isinstance(identity, str) and re.fullmatch(r"[a-f0-9]{12}", identity))
        require(identity not in ids, "Duplicate project item")
        ids.add(identity)
        kind = item.get("kind")
        require(isinstance(kind, str) and (kind in TYPES or kind == "other"))
        key = item.get("key")
        require(
            isinstance(key, str)
            and (not key or (kind == "image" and KEY.fullmatch(key)))
        )
        require(type(item.get("archived", False)) is bool)
        rows = item.get("versions")
        require(isinstance(rows, list) and rows, "Missing project revisions")
        for version, row in enumerate(rows, 1):
            require(isinstance(row, dict))
            name, size = row.get("file"), row.get("bytes")
            require(
                isinstance(name, str) and OBJECT.fullmatch(name), "Invalid object name"
            )
            require(type(size) is int and 0 <= size <= 2**63 - 1)
            require(objects.setdefault(name, size) == size, "Inconsistent object sizes")
            require(type(row.get("version")) is int and row["version"] == version)
            method = row.get("method")
            require(
                isinstance(method, str) and re.fullmatch(r"[a-z0-9_-]{1,64}", method)
            )
            base = row.get("input")
            require(
                type(base) is int and 1 <= base <= version, "Invalid revision input"
            )
            source = rows[base - 1]
            require(
                source.get("method") == "original" and source.get("input") == base,
                "Input must be an original revision",
            )
            require(
                method != "original" or source.get("file") == name,
                "Original revision has a different input",
            )
            annotations(row)
    return objects


def legacy(path, stage):
    """Convert the old .bof3.json.gz structure before applying normal validation."""
    with path.open("rb") as stream:
        compressed = stream.read(2) == b"\x1f\x8b"
    with gzip.open(path, "rb") if compressed else path.open("rb") as source:
        raw = source.read(LEGACY_LIMIT + 1)
    require(len(raw) <= LEGACY_LIMIT, "Browser backup exceeds 256 MiB uncompressed")
    data = metadata(raw)
    require(isinstance(data.get("files"), list) and isinstance(data.get("name"), str))
    items = []
    for asset in data["files"]:
        require(isinstance(asset, dict) and isinstance(asset.get("revisions"), list))
        name = filename(asset.get("name"))
        kind = KINDS.get(Path(name).suffix.lower()[1:], "other")
        rows = []
        for version, rev in enumerate(asset["revisions"], 1):
            require(
                isinstance(rev, dict)
                and isinstance(rev.get("body"), str)
                and "name" in rev
            )
            extra = annotations(rev)
            suffix = Path(extra["name"]).suffix.lower()
            payload = base64.b64decode(rev["body"], validate=True)
            file = hashlib.sha256(payload).hexdigest() + (
                suffix if re.fullmatch(r"\.[a-z0-9]{1,16}", suffix) else ".bin"
            )
            (stage / file).write_bytes(payload)
            rows.append(
                dict(
                    version=version,
                    method="original",
                    input=version,
                    file=file,
                    bytes=len(payload),
                    **extra,
                )
            )
        key = asset.get("key", "")
        items.append(
            {
                "id": secrets.token_hex(6),
                "name": name,
                "kind": "image" if key else kind,
                "key": key,
                "versions": rows,
                "archived": asset.get("archived", False),
            }
        )
    return {"version": 1, "name": data["name"], "items": items}


def unpack(path, stage):
    with ZipFile(path) as archive:
        files = archive.infolist()
        require(
            len(files) == len(set(archive.namelist())),
            "Duplicate ZIP member",
        )
        for entry in files:
            require(entry.filename == entry.orig_filename and not entry.flag_bits & 1)
            require(entry.compress_type in (ZIP_STORED, ZIP_DEFLATED))
            require(
                stat.S_IFMT(entry.external_attr >> 16) in (0, stat.S_IFREG),
                "Only regular files are supported",
            )
        require("project.json" in archive.namelist(), "Missing project.json")
        require(
            archive.getinfo("project.json").file_size <= MANIFEST_LIMIT,
            "Project manifest exceeds 16 MiB",
        )
        data = metadata(archive.read("project.json"))
        objects = validate(data)
        require(
            set(archive.namelist())
            == {"project.json", *("objects/" + file for file in objects)},
            "Missing or unexpected project object",
        )
        for name, size in objects.items():
            entry = archive.getinfo("objects/" + name)
            require(entry.file_size == size, "Incorrect project object size")
            with archive.open(entry) as src, (stage / name).open("xb") as target:
                shutil.copyfileobj(src, target, 1024**2)
            require((stage / name).stat().st_size == size, "Truncated project object")
            with (stage / name).open("rb") as src:
                require(
                    hashlib.file_digest(src, "sha256").hexdigest()
                    == name.split(".")[0],
                    "Incorrect project object digest",
                )
        return data, objects


def import_project(store, path):
    """Append a complete, verified archive in the caller's workspace transaction."""
    with tempfile.TemporaryDirectory(dir=store.folder) as temp:
        stage = Path(temp)
        with path.open("rb") as src:
            zipped = src.read(2) == b"PK"
        try:
            if zipped:
                data, objects = unpack(path, stage)
            else:
                data = legacy(path, stage)
                objects = validate(data)
        except (BadZipFile, EOFError, zlib.error, RecursionError) as error:
            raise ValueError("Invalid or truncated Studio backup") from error
        for file in objects:
            require(
                store.put(stage / file) == (file, objects[file]),
                "Could not store project object",
            )
        db = store.db
        db.execute("""CREATE TABLE IF NOT EXISTS portable_metadata(
            id TEXT PRIMARY KEY REFERENCES items(id), project_name TEXT, annotations TEXT NOT NULL
        )""")
        existing = {row[0] for row in db.execute("SELECT id FROM items")}
        for item in data["items"]:
            identity = item["id"]
            while identity in existing:
                identity = secrets.token_hex(6)
            existing.add(identity)
            db.execute(
                "INSERT INTO items(id,name,kind,key,removed) VALUES(?,?,?,?,?)",
                (
                    identity,
                    item["name"],
                    item["kind"],
                    item["key"],
                    item.get("archived", False),
                ),
            )
            db.executemany(
                "INSERT INTO versions(id,version,file,bytes,method,input) VALUES(?,?,?,?,?,?)",
                (
                    (
                        identity,
                        v["version"],
                        v["file"],
                        v["bytes"],
                        v["method"],
                        v["input"],
                    )
                    for v in item["versions"]
                ),
            )
            db.execute(
                "INSERT INTO portable_metadata VALUES(?,?,?)",
                (
                    identity,
                    data.get("name"),
                    json.dumps([annotations(v) for v in item["versions"]]),
                ),
            )
        return data.get("name")


def decorate(store, items):
    """Round-trip imported metadata without changing the existing catalog API."""
    data = {"version": 1, "items": items}
    if store.name:
        data["name"] = store.name
    if not store.db.execute(
        "SELECT 1 FROM sqlite_master WHERE type='table' AND name='portable_metadata'"
    ).fetchone():
        return data
    names = set()
    for item in items:
        row = store.db.execute(
            "SELECT project_name,annotations FROM portable_metadata WHERE id=?",
            (item["id"],),
        ).fetchone()
        if row:
            names.add(row[0])
            for version, extra in zip(
                item["versions"], json.loads(row[1]), strict=True
            ):
                version.update(annotations(extra))
    if "name" not in data and len(names) == 1 and None not in names:
        data["name"] = names.pop()
    return data
