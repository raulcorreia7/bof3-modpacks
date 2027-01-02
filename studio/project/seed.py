"""Rebuild a local Faithful texture workspace from a private offline release."""

import argparse
import json
import re
import shutil
import tempfile
from contextlib import ExitStack
from pathlib import Path
from zipfile import ZipFile

from pack_writer import iter_packs

from ..preview import render
from ..sources import RENDER, load_sources, publish_pairs, stage_sources
from ..styles import edition_root
from ..textures import extract
from ..verify import verify_pack, verify_textures


def copy_packs(release: Path, stage: Path) -> set[str]:
    source = edition_root(release, "faithful") / "packs"
    base = edition_root(stage, "faithful")
    packs = base / "packs"
    packs.mkdir(parents=True)
    for name in ("catalog.json", "SHA256SUMS.txt"):
        shutil.copyfile(source / name, packs / name)
    rows = json.loads((packs / "catalog.json").read_bytes())["packs"]
    print(f"Checking {len(rows)} Faithful archives", flush=True)
    names = {path.name for path in iter_packs(source)}
    if sorted(names) != sorted(row["file"] for row in rows):
        raise ValueError(f"Pack list differs from catalog in {source}")
    keys = set()
    for row in rows:
        name = row["file"]
        if not re.fullmatch(r"faithful-[a-z0-9-]+\.(?:zip|pk4)", name):
            raise ValueError(f"Unexpected Faithful pack {name}")
        path = packs / name
        shutil.copyfile(source / name, path)
        verify_pack(path, row)
        keys.update(row["textures"])
        with ZipFile(path) as archive:
            for member in archive.namelist():
                if member.startswith(("media/brightmaps/", "media/coverage/")):
                    target = base / member.removeprefix("media/")
                    target.parent.mkdir(exist_ok=True)
                    target.write_bytes(archive.read(member))
    return keys


def copy_maps(release: Path, stage: Path):
    source = release / "maps"
    index = release / "map-packs.json"
    if not index.is_file():
        index = source / "index.json"
    if not index.is_file():
        return
    rows = json.loads(index.read_bytes())
    packs = edition_root(stage, "faithful") / "packs"
    available = {path.name for path in iter_packs(packs)}
    maps = stage / "maps"
    maps.mkdir()
    for row in rows:
        area = row["area"]
        if not re.fullmatch(r"area[0-9]{3}", area) or set(row["packs"]) - available:
            raise ValueError(f"Invalid map or unknown pack for {area}")
        if (source / area).is_dir():
            shutil.copytree(source / area, maps / area)
    (maps / "index.json").write_text(json.dumps(rows, separators=(",", ":")))


def seed(release: Path, root: Path):
    release = release.resolve(strict=True)
    root = root.resolve()
    if root.is_relative_to(release) or release.is_relative_to(root):
        raise ValueError("Use separate release and workspace directories")
    targets = ("originals", "editions/faithful", "maps", "sources.json")
    for path in (root / "work", root / "editions"):
        if path.is_symlink():
            raise ValueError(f"Unexpected symlink {path}")
    for name in (*targets, RENDER):
        path = root / name
        if path.is_symlink() or path.exists():
            raise FileExistsError(path)
    root.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory(dir=root) as folder, ExitStack() as rollback:
        stage = Path(folder)
        keys = copy_packs(release, stage)
        copy_maps(release, stage)
        sources = load_sources(release / "sources.json")
        missing = keys - sources.keys()
        if missing:
            raise ValueError(f"Missing render capture {min(missing)}")
        print(f"Validating and copying {len(sources)} capture pairs", flush=True)
        index = stage_sources(root, stage, sources, copy=True)
        print(f"Decoding {len(keys)} original textures", flush=True)
        extract(
            edition_root(stage, "faithful") / "packs",
            load_sources(index),
            stage / "originals",
        )
        print("Rendering Faithful previews", flush=True)
        render(stage)
        verify_textures(stage, "faithful", pixels=True)

        publish_pairs(root, stage, rollback)
        for name in targets:
            source, target = stage / name, root / name
            if not source.exists():
                continue
            if target.is_symlink() or target.exists():
                raise FileExistsError(target)
            if not target.parent.exists():
                target.parent.mkdir()
                rollback.callback(target.parent.rmdir)
            source.rename(target)
            rollback.callback(target.rename, source)
        rollback.pop_all()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "release",
        type=Path,
        help="Installed Studio root with raw captures and Faithful packs",
    )
    parser.add_argument(
        "root", type=Path, help="Fresh workspace, optionally with prepared disc data"
    )
    args = parser.parse_args()
    seed(args.release, args.root)


if __name__ == "__main__":
    main()
