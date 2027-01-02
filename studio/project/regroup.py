"""Move selected render keys to a single small pack in each installed edition."""

import argparse
import json
import re
import tempfile
from collections import defaultdict
from contextlib import ExitStack
from pathlib import Path
from zipfile import ZipFile

from faithful import catalog
from pack_writer import iter_packs, resolve_pack, write_pack

from ..styles import EDITION_INFO, EDITIONS, edition_root
from ..textures import index_packs


def selection(paths):
    keys = {
        row["key"]
        for path in paths
        for row in json.loads(path.read_text())
        if not row.get("blank", False)
    }
    if not keys:
        raise ValueError("Select nonblank render keys")
    return keys


def split_pack(path, keys, dest, moved):
    with ZipFile(path) as archive:
        entries = {name: archive.read(name) for name in archive.namelist()}
    for key in keys:
        png = f"media/render/{key}.png"
        moved[png] = entries.pop(png)
        for layer in ("brightmaps", "coverage"):
            mask = f"media/{layer}/{key}.png"
            if mask in entries:
                moved[mask] = entries.pop(mask)
    if any(name.startswith("media/render/") for name in entries):
        write_pack(dest, entries)
    elif set(entries) != {"mod.toml"}:
        raise ValueError(f"Unexpected remaining assets in {path}")


def prepare(root, stage, edition, group, part, owners, records, updates, moves):
    base = edition_root(root, edition)
    packs = base / "packs"
    index = index_packs(packs)
    if index.keys() != records.keys():
        raise ValueError(f"Unexpected texture count in {edition}")
    label = f"{edition}-{group}-{part:02d}"
    if resolve_pack(packs, label).exists() or (
        part == 1 and iter_packs(packs, f"{edition}-{group}-")
    ):
        raise FileExistsError(label)
    name = f"{EDITION_INFO[edition]['label']} {group.title()} {part:02d}"
    manifest = f'api_version = 1\nid = "{label}"\nname = "{name}"\ntextures = true\n'
    entries = {"mod.toml": manifest.encode()}
    staged = stage / packs.relative_to(root)
    staged.mkdir(parents=True)
    for path in iter_packs(packs):
        if path.stem not in owners:
            (staged / path.name).hardlink_to(path)
    for owner, keys in owners.items():
        path = resolve_pack(packs, owner)
        if any(index.get(key) != path for key in keys):
            raise ValueError(f"Incorrect ownership in {path}")
        split_pack(path, keys, staged / path.name, entries)
        updates.append(path)
        folders = [base / "upscaled"]
        if edition == "faithful":
            folders.append(root / "originals")
        for folder in folders:
            for key in keys:
                moves.append(
                    (folder / owner / f"{key}.png", folder / label / f"{key}.png")
                )
    if len(entries) > 901 or sum(map(len, entries.values())) > 8 * 1024**2:
        raise ValueError("Selection exceeds one small pack")
    write_pack(staged / f"{label}.zip", entries)
    if index_packs(staged).keys() != index.keys():
        raise ValueError(f"Key mismatch in {edition}")
    catalog(staged, edition)
    updates.extend(
        packs / filename
        for filename in (f"{label}.zip", "SHA256SUMS.txt", "catalog.json")
    )


def publish(root, stage, updates, moves):
    # Keep replaced archives and indexes until every edition is ready.
    with ExitStack() as rollback:
        for folder in {dest.parent for _, dest in moves}:
            if not folder.exists():
                folder.mkdir()
                rollback.callback(folder.rmdir)
        for source, dest in moves:
            if dest.exists() or dest.is_symlink() or dest.parent.is_symlink():
                raise FileExistsError(dest)
            source.rename(dest)
            rollback.callback(dest.rename, source)
        for i, path in enumerate(updates):
            staged = stage / path.relative_to(root)
            if path.exists():
                backup = stage / f"old-{i}"
                path.rename(backup)
                rollback.callback(backup.rename, path)
            if staged.exists():
                staged.rename(path)
                rollback.callback(path.rename, staged)
        for folder in {src.parent for src, _ in moves}:
            if not any(folder.iterdir()):
                folder.rmdir()
                rollback.callback(folder.mkdir)
        rollback.pop_all()


def regroup(root, group, keys, *, part=1, dry_run=False):
    if not 1 <= part <= 99:
        raise ValueError("Part must be between 01 and 99")
    if not keys or not re.fullmatch("[a-z][a-z0-9]{0,20}", group):
        raise ValueError("Specify render keys and a simple lower-case group")
    metadata = root / "originals/textures.json"
    records = json.loads(metadata.read_text())
    indexed = {r["id"]: r for r in records}
    if len(indexed) != len(records) or not keys <= indexed.keys():
        raise ValueError(
            f"Duplicate metadata or unknown keys {sorted(keys - indexed.keys())}"
        )
    owners = defaultdict(set)
    for key in keys:
        row = indexed[key]
        if not re.fullmatch(r"faithful-[a-z0-9-]+", row["pack"]):
            raise ValueError("Invalid source pack")
        owners[row["pack"]].add(key)
        row["pack"] = f"faithful-{group}-{part:02d}"
    editions = [e for e in EDITIONS if (edition_root(root, e) / "packs").is_dir()]
    if "faithful" not in editions:
        raise ValueError("Missing Faithful packs")
    with tempfile.TemporaryDirectory(dir=root) as work:
        stage = Path(work)
        updates = []
        moves = []
        for edition in editions:
            names = {
                name.replace("faithful-", edition + "-", 1): subset
                for name, subset in owners.items()
            }
            prepare(root, stage, edition, group, part, names, indexed, updates, moves)
        (stage / "originals").mkdir()
        (stage / "originals/textures.json").write_text(json.dumps(records, indent=1))
        updates.append(metadata)
        for source, dest in moves:
            if not source.is_file() or source.is_symlink() or dest.parent.exists():
                raise ValueError(f"Cannot move {source} to {dest}")
        if not dry_run:
            publish(root, stage, updates, moves)
        print(
            "Checked" if dry_run else "Moved",
            len(keys),
            "keys from",
            len(owners),
            "packs across",
            len(editions),
            "editions",
        )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("group")
    parser.add_argument("indexes", nargs="+", type=Path)
    parser.add_argument(
        "--part", type=int, default=1, help="New pack number within the group (01–99)"
    )
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args()
    regroup(
        args.root,
        args.group,
        selection(args.indexes),
        part=args.part,
        dry_run=args.dry_run,
    )


if __name__ == "__main__":
    main()
