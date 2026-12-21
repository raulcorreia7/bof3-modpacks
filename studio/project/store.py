"""Small transactional index over immutable, content-addressed working files."""

import hashlib
import os
import re
import secrets
import sqlite3
import tempfile
from contextlib import closing, contextmanager
from pathlib import Path

TYPES = {
    "image": "png jpeg jpg webp tif tiff bmp gif exr psd kra ase aseprite svg avif tga ktx2 dds",
    "audio": "wav flac ogg opus mp3 aif aiff mid midi sf2 sfz seq vag vab xa",
    "model": "glb gltf blend fbx dae usd usdz usda usdc obj ply stl 3mf",
    "video": "mkv mp4 webm mov avi str",
    "shader": "hlsl glsl vert frag comp wgsl metal spv shader",
    "font": "ttf otf woff woff2 bdf fnt sfd",
    "data": "json csv toml txt md ini yml yaml lua luau xml gpl pal clut",
}
KINDS = {ext: kind for kind, extensions in TYPES.items() for ext in extensions.split()}
SCHEMA = """
CREATE TABLE IF NOT EXISTS items(
    id TEXT PRIMARY KEY, name TEXT NOT NULL, kind TEXT NOT NULL,
    key TEXT NOT NULL DEFAULT '', removed INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS versions(
    id TEXT REFERENCES items(id), version INTEGER NOT NULL, file TEXT NOT NULL,
    bytes INTEGER NOT NULL, method TEXT NOT NULL, input INTEGER NOT NULL,
    PRIMARY KEY (id, version)
);
"""
CATALOG = """
CREATE TABLE IF NOT EXISTS drafts(
    id TEXT PRIMARY KEY, name TEXT, active INTEGER NOT NULL DEFAULT 0
);
INSERT OR IGNORE INTO drafts(id, active) VALUES ('studio', 1);
"""


def draft_name(value):
    value = value.strip()
    if not value or len(value) > 1024 or any(ord(c) < 32 for c in value):
        raise ValueError("Choose a project name of 1 to 1024 characters on one line")
    return value


def _index(folder, catalog, draft, create):
    with closing(sqlite3.connect(catalog, timeout=30)) as db:
        db.executescript(CATALOG)
        if create:
            draft = secrets.token_hex(6)
        elif draft == "active":
            draft = db.execute("SELECT id FROM drafts WHERE active=1").fetchone()
            if not draft:
                raise ValueError("Open a project to continue")
            draft = draft[0]
        elif not db.execute("SELECT 1 FROM drafts WHERE id=?", (draft,)).fetchone():
            raise ValueError("Unknown project")
    if draft == "studio":
        return draft, folder / "index.sqlite"
    if not re.fullmatch(r"[a-f0-9]{12}", draft):
        raise ValueError("Invalid project ID")
    directory = folder / "drafts"
    database = directory / f"{draft}.sqlite"
    if create:
        directory.mkdir(exist_ok=True)
        database.touch(exist_ok=False)
    elif not database.is_file():
        raise ValueError("Missing project index")
    return draft, database


@contextmanager
def project(root, *, edit, draft="studio", create=None):
    folder = root / "projects/studio"
    catalog = folder / "drafts.sqlite"
    for path in (folder, folder / "objects", folder / "drafts", catalog):
        if path.resolve() != path:
            raise ValueError("Choose a local project directory without links")
    folder.mkdir(exist_ok=True, parents=True)
    (folder / "objects").mkdir(exist_ok=True)
    if create is not None:
        create = draft_name(create)
    draft, database = _index(folder, catalog, draft, create is not None)
    if database.is_symlink():
        raise ValueError("Choose a local project directory without links")
    try:
        with closing(sqlite3.connect(database, timeout=30)) as db:
            db.row_factory = sqlite3.Row
            db.execute("PRAGMA foreign_keys = ON")
            db.execute("ATTACH DATABASE ? AS catalog", (os.fspath(catalog),))
            db.executescript(SCHEMA)
            # BEGIN IMMEDIATE also locks the shared catalog. A failed import
            # cannot remove an object committed by another draft's writer.
            db.execute("BEGIN IMMEDIATE" if edit or create else "BEGIN")
            store = Store(db, folder, draft)
            with store.transaction(create):
                yield store
    except BaseException:
        if create is not None:
            with closing(sqlite3.connect(catalog, timeout=30)) as db:
                if not db.execute(
                    "SELECT 1 FROM drafts WHERE id=?", (draft,)
                ).fetchone():
                    database.unlink(missing_ok=True)
        raise


class Store:
    def __init__(self, db, folder, draft):
        self.db = db
        self.folder = folder
        self.draft = draft
        self.objects = folder / "objects"
        self.created = set()

    @contextmanager
    def transaction(self, create):
        try:
            if create is not None:
                self.db.execute(
                    "INSERT INTO catalog.drafts(id,name) VALUES (?,?)",
                    (self.draft, create),
                )
                self.activate()
            yield
            self.db.commit()
        except BaseException:
            if self.db.in_transaction:
                for path in self.created:
                    path.unlink(missing_ok=True)
                self.db.rollback()
            raise

    def projects(self):
        return [
            (row["id"], row["name"] or "My project")
            for row in self.db.execute(
                "SELECT id,name FROM catalog.drafts ORDER BY rowid"
            )
        ]

    @property
    def name(self):
        return self.db.execute(
            "SELECT name FROM catalog.drafts WHERE id=?", (self.draft,)
        ).fetchone()[0]

    def activate(self):
        self.db.execute("UPDATE catalog.drafts SET active=(id=?)", (self.draft,))

    def rename(self, name):
        self.db.execute(
            "UPDATE catalog.drafts SET name=? WHERE id=?",
            (draft_name(name), self.draft),
        )

    def path(self, file):
        if not re.fullmatch(r"[a-f0-9]{64}(?:\.[a-z0-9]{1,16})?", file):
            raise ValueError("Invalid project object")
        path = self.objects / file
        if path.is_symlink() or not path.is_file():
            raise ValueError(f"Missing project file {file}")
        return path

    def put(self, source):
        if not source.is_file():
            raise ValueError(f"Choose a file to import ({source.name})")
        suffix = source.suffix.lower()
        if not re.fullmatch(r"\.[a-z0-9]{1,16}", suffix):
            suffix = ".bin"
        digest = hashlib.sha256()
        with tempfile.TemporaryDirectory(dir=self.folder) as temp:
            path = Path(temp) / "copy"
            with source.open("rb") as src, path.open("wb") as target:
                while data := src.read(1024 * 1024):
                    digest.update(data)
                    target.write(data)
                size = target.tell()
            name = digest.hexdigest() + suffix
            dest = self.objects / name
            if dest.exists() or dest.is_symlink():
                with self.path(name).open("rb") as current:
                    if (
                        hashlib.file_digest(current, "sha256").digest()
                        != digest.digest()
                    ):
                        raise ValueError(f"Damaged project object {name}")
            else:
                path.replace(dest)
                self.created.add(dest)
        return name, size

    def add(self, source, key=""):
        identity = secrets.token_hex(6)
        kind = KINDS.get(source.suffix.lower().lstrip("."), "other")
        if key and kind != "image":
            raise ValueError("Only images can replace textures")
        self.db.execute(
            "INSERT INTO items(id, name, kind, key) VALUES (?, ?, ?, ?)",
            (identity, source.name, kind, key),
        )
        self.write(identity, source)
        return identity

    def item(self, identity):
        row = self.db.execute("SELECT * FROM items WHERE id=?", (identity,)).fetchone()
        if not row:
            raise ValueError("Unknown project item")
        return row

    def revision(self, identity, version=None):
        rows = self.db.execute(
            "SELECT * FROM versions WHERE id=? AND (? IS NULL OR version=?) ORDER BY version DESC LIMIT 1",
            (identity, version, version),
        )
        row = rows.fetchone()
        if row is None:
            raise ValueError("Unknown revision")
        return row

    def write(self, identity, source, method="original", base=None):
        row = self.item(identity)
        if row["removed"]:
            raise ValueError("Restore this item before editing")
        if (
            method == "original"
            and KINDS.get(source.suffix.lower().lstrip("."), "other") != row["kind"]
        ):
            raise ValueError("Import a different type as a new project item")
        name, size = self.put(source)
        previous = self.db.execute(
            "SELECT COALESCE(MAX(version),0) FROM versions WHERE id=?", (identity,)
        ).fetchone()[0]
        self.db.execute(
            "INSERT INTO versions VALUES (?,?,?,?,?,?)",
            (identity, previous + 1, name, size, method, base or previous + 1),
        )

    def revert(self, identity, version):
        active = self.revision(identity)
        row = self.revision(identity, version)
        if self.item(identity)["removed"]:
            raise ValueError("Restore this item before reverting")
        self.path(row["file"])
        self.db.execute(
            "INSERT INTO versions VALUES (?,?,?,?,?,?)",
            (
                identity,
                active["version"] + 1,
                row["file"],
                row["bytes"],
                row["method"],
                row["input"],
            ),
        )

    def items(self):
        for row in self.db.execute("""
            SELECT i.*, v.version, v.method, v.bytes, v.file, src.file AS source
            FROM items AS i JOIN versions AS v ON v.id=i.id
            JOIN versions AS src ON src.id=i.id AND src.version=1
            WHERE v.version=(SELECT max(version) FROM versions WHERE id=i.id)
            ORDER BY i.rowid
        """):
            item = dict(row)
            item.update(
                path=os.fspath(self.path(item.pop("file"))),
                source=os.fspath(self.path(item["source"])),
                versions=item["version"],
                removed=bool(item["removed"]),
            )
            yield item
