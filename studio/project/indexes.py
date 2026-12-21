"""Write plain UTF-8 metadata and read catalogs from older Studio libraries."""

import hashlib
import json
from pathlib import Path
from tempfile import NamedTemporaryFile, TemporaryDirectory


def write(path: Path, data):
    raw = json.dumps(data, ensure_ascii=False, separators=(",", ":"), allow_nan=False)
    write_serialized(path, raw)


def write_serialized(path: Path, raw: str):
    if path.is_symlink() or path.parent.is_symlink():
        raise ValueError(f"Choose a local catalog file {path}")
    with NamedTemporaryFile(dir=path.parent, delete=False) as handle:
        temp = Path(handle.name)
        try:
            handle.write((raw + "\n").encode())
            handle.close()
            temp.replace(path)
        finally:
            temp.unlink(missing_ok=True)


def locate(path: Path):
    previous = path.with_suffix(".js")
    if not path.exists() and not path.is_symlink() and previous.is_file():
        return previous
    return path


def read(path: Path, previous_prefix: str):
    source = locate(path)
    if source.is_symlink():
        raise ValueError(f"Choose a local catalog file {source}")
    text = source.read_text(encoding="utf-8").strip()
    if source.suffix == ".js":
        if not text.startswith(previous_prefix) or not text.endswith(";"):
            raise ValueError(f"Unexpected catalog wrapper in {source}")
        text = text[len(previous_prefix) : -1]
    return json.loads(text)


def swatches(root: Path):
    """Use compact palette records only for the source that produced them."""
    folder = root / "palettes"
    compact = folder / "swatches.json"
    source = folder / "index.json"
    if folder.is_symlink() or compact.is_symlink() or source.is_symlink():
        return None
    if not compact.is_file() or not source.is_file():
        return None
    try:
        index = json.loads(compact.read_bytes())
        with source.open("rb") as stream:
            digest = hashlib.file_digest(stream, "sha256").hexdigest()
    except (ValueError, OSError):
        return None
    if isinstance(index, dict) and index.get("sourceSha256") == digest:
        return index
    return None


CATALOGS = {"data": "gameData", "bindings": "assetBindings", "dialogue": "dialogueData"}


def publish_catalog(folder: Path, data):
    """Mark exactly the JSON a project stage published for the network editor."""
    from .regroup import publish

    folder = folder.absolute()
    targets = [folder / "index.json", folder / "index.sha256"]
    if folder.resolve() != folder or any(
        p.is_symlink() or (p.exists() and not p.is_file()) for p in targets
    ):
        raise ValueError(f"Expected a local catalog directory {folder}")
    folder.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=folder) as temp:
        stage = Path(temp)
        source = stage / "index.json"
        write(source, data)
        digest = hashlib.sha256(source.read_bytes()).hexdigest()
        proof = stage / "index.sha256"
        proof.write_text(digest + "\n", encoding="ascii")
        proof.chmod(0o600)
        publish(folder, stage, targets, [])


def published(folder: Path):
    """Accept an exact publication stamp or the exact older browser payload."""
    source = folder / "index.json"
    if not source.is_file() or source.resolve() != source.absolute():
        return None
    data = source.read_bytes()
    stamp = folder / "index.sha256"
    if stamp.is_symlink():
        return None
    if stamp.exists():
        expected = hashlib.sha256(data).hexdigest().encode("ascii") + b"\n"
        if stamp.is_file() and stamp.read_bytes() == expected:
            return data
        return None
    script = folder / "index.js"
    name = CATALOGS.get(folder.name)
    if name and script.is_file() and not script.is_symlink():
        body = data.removesuffix(b"\n").removesuffix(b"\r")
        wrapper = b"window." + name.encode("ascii") + b"=" + body + b";"
        if script.read_bytes().rstrip(b"\r\n") == wrapper:
            return data
    return None
