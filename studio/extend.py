"""Add previously unseen runtime captures to installed editions as independent packs."""

import argparse
import json
import re
import shutil
import tempfile
from contextlib import ExitStack
from pathlib import Path

from PIL import Image

from faithful import catalog, collect, pack_group
from pack_writer import iter_packs
from texture_pack import padded_rgb

from .preview import render
from .processing.rework import DEFAULT_COMFY, DEFAULT_MODELS
from .revamp import build_edition
from .sources import publish_pairs, stage_sources
from .styles import EDITIONS, edition_root
from .textures import extract, index_packs


def prepare_captures(stage, new, group):
    captures = stage / "captures"
    captures.mkdir()
    for path in new.values():
        for file in (path, path.with_suffix(".json")):
            shutil.copyfile(file, captures / file.name)
    collect([(group, captures)])
    images = []
    for key in new:
        w, h, rgb = padded_rgb(captures / f"{key}.bin")
        output = stage / f"{key}.png"
        Image.frombytes("RGB", (w, h), rgb).resize(
            (4 * w, 4 * h), Image.Resampling.BICUBIC
        ).save(output)
        images.append(output)
    packs = edition_root(stage, "faithful") / "packs"
    packs.mkdir(parents=True)
    pack_group(packs, group, images)
    extract(
        packs,
        {key: captures / path.name for key, path in new.items()},
        stage / "originals",
    )
    render(stage)


def publish(root, stage, editions, sources):
    additions = list((stage / "originals").glob("faithful-*"))
    indexes = []
    for edition in editions:
        dest = edition_root(stage, edition)
        packs = dest / "packs"
        additions.extend(iter_packs(packs))
        additions.extend((dest / "upscaled").iterdir())
        # Include existing packs only when calculating the combined catalogs.
        for previous in iter_packs(edition_root(root, edition) / "packs"):
            (packs / previous.name).hardlink_to(previous)
        catalog(packs, edition)
        indexes.extend([packs / "catalog.json", packs / "SHA256SUMS.txt"])

    records = stage / "originals/textures.json"
    combined = json.loads((root / "originals/textures.json").read_text()) + json.loads(
        records.read_text()
    )
    records.write_text(json.dumps(combined, indent=1))
    manifest = stage_sources(root, stage, sources)
    indexes.extend([records, manifest])

    # Finish all rendering, indexing and backups before touching the installed files.
    targets = {p: root / p.relative_to(stage) for p in additions + indexes}
    for path in additions:
        target = targets[path]
        if target.exists() or target.is_symlink():
            raise FileExistsError(target)
    backups = {}
    for i, index in enumerate(indexes):
        backup = stage / f"backup-{i}"
        backup.hardlink_to(targets[index])
        backups[index] = backup

    with ExitStack() as rollback:
        publish_pairs(root, stage, rollback)
        for path in additions:
            path.rename(targets[path])
            rollback.callback(targets[path].rename, path)
        for index in indexes:
            index.replace(targets[index])
            rollback.callback(backups[index].replace, targets[index])
        rollback.pop_all()
    return len(combined)


def extend(root, folder, group, comfy=DEFAULT_COMFY, models=DEFAULT_MODELS):
    if not re.fullmatch("[a-z][a-z0-9]{0,20}", group):
        raise ValueError("Choose a simple lower-case group name")
    if not folder.is_dir():
        raise NotADirectoryError(folder)
    base = edition_root(root, "faithful") / "packs"
    existing = index_packs(base)
    new = {p.stem: p for p in folder.glob("*.bin") if p.stem not in existing}
    if not new:
        print("No unseen keys")
        return
    if iter_packs(base, f"faithful-{group}-"):
        raise ValueError("Choose an unused group name")
    editions = [e for e in EDITIONS if (edition_root(root, e) / "packs").is_dir()]
    for edition in editions[1:]:
        if index_packs(edition_root(root, edition) / "packs").keys() != existing.keys():
            raise ValueError(f"{edition} keys differ from Faithful")
    with tempfile.TemporaryDirectory(dir=root) as work:
        stage = Path(work)
        prepare_captures(stage, new, group)
        for edition in editions[1:]:
            build_edition(stage, edition, comfy, models)
        count = publish(
            root,
            stage,
            editions,
            {key: str(path.resolve()) for key, path in new.items()},
        )
        print(len(new), "new keys,", count, "total")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("root", "captures"):
        parser.add_argument(name, type=Path)
    parser.add_argument("group")
    parser.add_argument("--comfy", type=Path, default=DEFAULT_COMFY)
    parser.add_argument("--models", type=Path, default=DEFAULT_MODELS)
    args = parser.parse_args()
    extend(args.root, args.captures, args.group, args.comfy, args.models)


if __name__ == "__main__":
    main()
