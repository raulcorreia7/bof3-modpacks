"""Append an extracted enemy project and its completed layers to Studio."""

import argparse
import filecmp
import json
import re
import shutil
import tempfile
from pathlib import Path

from ..paths import build_root
from ..sources import load_prepared
from . import characters, sprites

PREPARED = Path("work/t2-prepared")
INDEX = Path("frames/index.json")


def read(path):
    return json.loads(path.read_text())


def publish(path, text):
    if path.exists() and path.read_text() == text:
        return
    with tempfile.NamedTemporaryFile("w", dir=path.parent, delete=False) as tmp:
        tmp.write(text)
    if path.exists():
        shutil.copymode(path, tmp.name)
    Path(tmp.name).replace(path)


def extend(rows, additions, field):
    known = {r[field]: r for r in rows}
    if len(known) != len(rows):
        raise ValueError(f"Duplicate {field} in installed index")
    for row in additions:
        key = row[field]
        if key in known and known[key] != row:
            raise ValueError(f"Conflicting {field} {key}")
        known[key] = row
    return list(known.values())


def metadata(source, target):
    index = read(source / INDEX)
    additions = load_prepared(source / PREPARED, "sprites")["sprites"]
    names = read(source / "enemies.json")
    evidence = read(source / "enemy-sources.json")
    if len(index) != len(additions) or {r["folder"] for r in index} != names.keys():
        raise ValueError("Missing sheet or identity")
    folders = {s["id"]: s["folder"] for s in index}
    if len(folders) != len(index) or len(names) != len(index):
        raise ValueError("Duplicate sheet")
    for row in additions:
        bank = row["bank"]
        section = row["section"]
        if (
            not isinstance(section, int)
            or section < 0
            or not re.fullmatch(r"enemy_[0-9]+_[0-9]+", bank)
            or folders.get(row["id"]) != f"{bank}-s{section}"
        ):
            raise ValueError(f"Unexpected enemy bank {bank}")
        for key, suffix in (
            ("path", ".png"),
            ("json", ".json"),
            ("frames_dir", "_frames"),
        ):
            relative = PREPARED / "sprites" / bank / f"s{section}{suffix}"
            if (
                Path(row[key]).parts[-len(relative.parts) :] != relative.parts
                or not (source / relative).exists()
            ):
                raise ValueError(f"Missing or inconsistent {relative}")
            row[key] = str(target / relative)
    if {r["bank"] for r in additions} != evidence["sheets"].keys():
        raise ValueError("Source evidence does not cover the supplied banks")
    prepared = read(target / PREPARED / "prepared.json")
    rows = extend(prepared["sprites"], additions, "id")
    prepared["sprites"] = rows
    banks = len({row["bank"] for row in rows})
    stats = prepared.setdefault("stats", {})
    stats.setdefault("sprites", {}).update(
        banks=banks, sheets=len(rows), frames=sum(r["frame_count"] for r in rows)
    )
    stats.setdefault("coverage", {}).update(sprites=len(rows), sprite_banks=banks)
    frames = extend(read(target / INDEX), index, "folder")
    if (
        len(rows) != len(frames)
        or {r["id"] for r in rows} != {r["id"] for r in frames}
        or any(not re.fullmatch(r"[a-zA-Z0-9_-]+", f["folder"]) for f in frames)
    ):
        raise ValueError("Prepared and frame indexes differ")
    for filename, payload, field in (
        ("enemy-sources.json", evidence, "sheets"),
        ("enemies.json", names, None),
    ):
        if (target / filename).exists():
            old = read(target / filename)
            if field:
                old, payload = old[field], payload[field]
            if not old.items() <= payload.items():
                raise ValueError(f"Existing {filename} has different records")
    updates = {
        PREPARED / "prepared.json": prepared,
        INDEX: frames,
        Path("enemies.json"): names,
        Path("enemy-sources.json"): evidence,
    }
    dirs = [PREPARED / "sprites" / bank for bank in evidence["sheets"]]
    dirs.extend(Path("frames") / folder for folder in names)
    return updates, dirs


def source_crops(source):
    # A portable project can move after extraction. Resolve all frame paths
    # against the supplied tree, never a previous workstation's location.
    rows = read(source / PREPARED / "prepared.json")["sprites"]
    for row in rows:
        native = (
            source / PREPARED / "sprites" / row["bank"] / f"s{row['section']}_frames"
        )
        row["frames_dir"] = str(native)
    with tempfile.TemporaryDirectory() as tmp:
        view = Path(tmp)
        (view / "frames").symlink_to(source / "frames", target_is_directory=True)
        (view / PREPARED).mkdir(parents=True)
        (view / PREPARED / "prepared.json").write_text(json.dumps({"sprites": rows}))
        return {
            key: list(map(str, crop.paths))
            for key, crop in sprites.collect(view).items()
        }


def merge_layer(source, target, edition, crops, folders):
    base = Path("sprite-editions") / edition
    manifest = base / "manifest.json"
    if sprites.stored_recipe(source / base) != sprites.stored_recipe(target / base):
        raise ValueError(f"Cannot merge different sprite recipes for {edition}")
    incoming = read(source / manifest)
    if incoming != {"edition": edition, "crops": crops}:
        raise ValueError(f"Inconsistent source manifest for {edition}")
    existing = read(target / manifest)
    if existing["edition"] != edition:
        raise ValueError(f"Inconsistent target manifest for {edition}")
    merged = existing["crops"]
    for key, paths in crops.items():
        prior = merged.setdefault(key, [])
        overlap = [p for p in prior if p.split("/", 1)[0] in folders]
        if overlap and overlap != paths:
            raise ValueError(f"Conflicting paths for {edition}/{key}")
        if not overlap:
            prior.extend(paths)
    if sum(map(len, merged.values())) != len(
        {path for paths in merged.values() for path in paths}
    ):
        raise ValueError(f"Duplicate frame in {edition}")
    for paths in crops.values():
        for path in paths:
            if not (source / base / path).is_file():
                raise ValueError(f"Missing {edition}/{path}")
    return (
        manifest,
        json.dumps(existing, sort_keys=True),
        [base / folder for folder in folders],
    )


def check_tree(src, dst):
    if src.is_symlink() or dst.is_symlink():
        raise ValueError(f"Unexpected link at {src} or {dst}")
    if src.is_file():
        if dst.exists() and (
            not dst.is_file() or not filecmp.cmp(src, dst, shallow=False)
        ):
            raise ValueError(f"Conflicting file {dst}")
    elif src.is_dir():
        if dst.exists() and (
            not dst.is_dir()
            or {p.name for p in src.iterdir()} != {p.name for p in dst.iterdir()}
        ):
            raise ValueError(f"Conflicting directory {dst}")
        for entry in src.iterdir():
            check_tree(entry, dst / entry.name)
    else:
        raise ValueError(f"Unexpected source entry {src}")


def merge(source, target, editions=None):
    source, target = source.resolve(), target.resolve()
    if target.is_relative_to(source) or (
        source.is_relative_to(target)
        and source != build_root(target) / "validation/enemies"
    ):
        raise ValueError("Separate source and destination projects required")
    data, dirs = metadata(source, target)
    updates = {
        name: json.dumps(value, ensure_ascii=False, indent=2) + "\n"
        for name, value in data.items()
    }
    available = {
        p.name
        for p in (source / "sprite-editions").glob("*")
        if p.is_dir() and not p.name.startswith(".")
    }
    selected = available if editions is None else set(editions) - {"bicubic"}
    if not selected <= available:
        raise ValueError(f"Unfinished editions: {sorted(selected - available)}")
    crops = source_crops(source)
    for edition in sorted(selected):
        name, text, layer = merge_layer(
            source, target, edition, crops, data[Path("enemies.json")]
        )
        updates[name] = text
        dirs.extend(layer)
    # Check every collision before copying anything. New directories are
    # published whole, so an interrupted run can be retried.
    for rel in dirs:
        check_tree(source / rel, target / rel)
    installed = target / "characters.json"
    if installed.exists() and read(installed) != characters.build(target):
        raise ValueError("Existing characters.json contains custom or stale entries")
    with tempfile.TemporaryDirectory(dir=target, prefix=".import-") as tmp:
        stage = Path(tmp)
        for rel in dirs:
            if not (target / rel).exists():
                shutil.copytree(source / rel, stage / rel)
        # Present a read-only combined frame tree for the character index.
        for rel in (INDEX, Path("enemies.json")):
            (stage / rel).parent.mkdir(parents=True, exist_ok=True)
            (stage / rel).write_text(updates[rel])
        for row in data[INDEX]:
            rel = Path("frames") / row["folder"]
            if not (stage / rel).exists():
                (stage / rel).symlink_to(target / rel, target_is_directory=True)
        updates[Path("characters.json")] = (
            json.dumps(characters.build(stage), ensure_ascii=False, indent=2) + "\n"
        )
        for rel in dirs:
            if (stage / rel).exists() and not (stage / rel).is_symlink():
                (stage / rel).rename(target / rel)
        for rel, text in updates.items():
            publish(target / rel, text)
    return {"sheets": len(data[INDEX]), "layers": sorted(selected)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("target", type=Path)
    parser.add_argument(
        "--edition",
        action="append",
        help="Repeat to limit imports. Default includes every completed edition.",
    )
    args = parser.parse_args()
    print(merge(args.source, args.target, args.edition))


if __name__ == "__main__":
    main()
