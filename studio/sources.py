"""Import raw Enhanced draws into a relocatable Studio project."""

import argparse
import json
import re
import shutil
import tempfile
from contextlib import ExitStack
from pathlib import Path

from faithful import capture_info

RENDER = Path("work/render")


def dimensions(key):
    match = re.fullmatch(r"([1-9][0-9]{0,3})x([1-9][0-9]{0,3})-[a-f0-9]{16}", key)
    if not match:
        raise ValueError(f"Invalid render key {key}")
    return tuple(map(int, match.groups()))


def local_path(directory: Path, value: str | Path) -> Path:
    path = Path(value)
    if path.is_absolute():
        return path
    if ".." in path.parts or path.anchor:
        raise ValueError(f"Invalid relative path {value}")
    return directory / path


def load_sources(manifest: Path) -> dict[str, Path]:
    directory = manifest.absolute().parent
    return {
        key: local_path(directory, value)
        for key, value in json.loads(manifest.read_bytes()).items()
    }


def prepared_path(directory: Path, value: str) -> Path:
    # Older preparation tools wrote absolute paths. Prefer a relocated local
    # asset but retain explicit external inputs used by partial sheet projects.
    path = Path(value.replace("\\", "/"))
    prefix = "work/t2-prepared/"
    _, marker, tail = path.as_posix().rpartition("/" + prefix)
    if marker and ".." not in path.parts:
        local = local_path(directory, tail)
        if local.exists():
            return local
    return local_path(directory, path.as_posix().removeprefix(prefix))


def load_prepared(directory: Path, *groups: str) -> dict:
    directory = directory.absolute()
    prepared = json.loads((directory / "prepared.json").read_bytes())
    for group in groups:
        for row in prepared.get(group, []):
            row.update(
                (name, str(prepared_path(directory, row[name])))
                for name in ("path", "json", "frames_dir", "sidecar")
                if row.get(name)
            )
    return prepared


def discover(folders: list[Path]) -> dict[str, Path]:
    sources = {}
    for folder in folders:
        files = sorted(folder.absolute().rglob("*.bin"))
        if not files:
            raise ValueError(f"No render captures found under {folder}")
        for path in files:
            if path.stem in sources:
                raise ValueError(f"Duplicate capture {path.stem}")
            sources[path.stem] = path
    return sources


def require_same(source: Path, target: Path):
    if not source.samefile(target) and source.read_bytes() != target.read_bytes():
        raise ValueError(f"Conflicting capture {source.name}")


def stage_file(source: Path, destination: Path, *, copy: bool):
    if not copy and not source.is_symlink():
        try:
            destination.hardlink_to(source)
            return
        except OSError:
            # Cross-volume imports and some removable filesystems need copies.
            pass
    shutil.copyfile(source, destination)


def stage_sources(root: Path, stage: Path, additions: dict, *, copy=False) -> Path:
    root = root.absolute()
    for folder in (root / "work", root / RENDER):
        if folder.is_symlink():
            raise ValueError(f"Unexpected symlink {folder}")
    index = root / "sources.json"
    sources = load_sources(index) if index.exists() else {}
    for key, value in additions.items():
        source = local_path(root, value)
        previous = sources.setdefault(key, source)
        if previous != source:
            require_same(source, previous)
            require_same(source.with_suffix(".json"), previous.with_suffix(".json"))
    if not sources:
        raise ValueError("No render sources to import")

    portable = {}
    checked = set()
    for key, path in sources.items():
        dimensions(key)
        if path.name != f"{key}.bin":
            raise ValueError(f"Capture filename mismatch {path}")
        capture_info(path)
        shard = RENDER / key.split("-")[1][:2]
        if shard not in checked:
            if (root / shard).is_symlink():
                raise ValueError(f"Unexpected symlink {root / shard}")
            checked.add(shard)
        portable[key] = (shard / path.name).as_posix()
        for file in (path, path.with_suffix(".json")):
            target = root / shard / file.name
            if target.is_symlink():
                raise ValueError(f"Unexpected symlink {target}")
            if target == file:
                continue
            if target.exists():
                require_same(file, target)
                continue
            (stage / shard).mkdir(exist_ok=True, parents=True)
            stage_file(file, stage / shard / file.name, copy=copy)

    manifest = stage / "sources.json"
    manifest.write_text(json.dumps(portable, sort_keys=True, separators=(",", ":")))
    return manifest


def publish_pairs(root: Path, stage: Path, rollback: ExitStack):
    # Keep one undo log even for large imports. The first import can move the
    # whole tree, later imports merge only the newly added files in each shard.
    moved = []

    def restore():
        for source, target in reversed(moved):
            target.rename(source)

    def install(source, target):
        if target.is_symlink():
            raise ValueError(f"Unexpected symlink {target}")
        if not target.exists():
            source.rename(target)
            moved.append((source, target))
            return
        if not (source.is_dir() and target.is_dir()):
            raise FileExistsError(target)
        for child in source.iterdir():
            install(child, target / child.name)

    if not (stage / RENDER).exists():
        return
    work = root / "work"
    if not work.exists():
        work.mkdir()
        rollback.callback(work.rmdir)
    rollback.callback(restore)
    install(stage / RENDER, root / RENDER)


def consolidate(root: Path, additions: dict, *, copy=False) -> dict[str, Path]:
    root.mkdir(exist_ok=True, parents=True)
    index = root / "sources.json"
    with tempfile.TemporaryDirectory(dir=root) as folder, ExitStack() as rollback:
        stage = Path(folder)
        manifest = stage_sources(root, stage, additions, copy=copy)
        publish_pairs(root, stage, rollback)
        if not index.exists() or index.read_bytes() != manifest.read_bytes():
            manifest.replace(index)
        rollback.pop_all()
    return load_sources(index)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument(
        "--include",
        type=Path,
        action="append",
        default=[],
        help="Recursively import an additional directory of .bin and .json pairs",
    )
    parser.add_argument(
        "--copy",
        action="store_true",
        help="Copy new pairs even on the same volume",
    )
    args = parser.parse_args()
    paths = consolidate(args.root, discover(args.include), copy=args.copy)
    print(f"{len(paths)} verified render sources in {args.root / RENDER}")


if __name__ == "__main__":
    main()
