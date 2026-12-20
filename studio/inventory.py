"""Build the offline file and slot catalog from both extraction tiers."""

import argparse
import csv
import json
import shutil
from pathlib import Path

FIELDS = [
    "stage",
    "group",
    "section",
    "asset",
    "source",
    "slot",
    "format",
    "path",
    "bytes",
]


def slots(directory):
    catalog = json.loads((directory / "disc_catalog.json").read_text())
    result = {}
    for group in catalog["groups"]:
        for section in group["sections"]:
            for unit in section["units"]:
                for entry in unit["entries"]:
                    result[unit["archive"], str(entry["index"])] = (
                        group["title"],
                        section["title"],
                        unit["title"],
                    )
    if len(result) != catalog["entries"]:
        raise ValueError("Missing or repeated archive slots")
    return result


def extracted(directory):
    groups = slots(directory)
    remaining = set(groups)
    with (directory / "catalog/assets.jsonl").open() as records:
        for line in records:
            entry = json.loads(line)
            source, slot = entry["source"], entry["slot"]
            remaining.discard((source, slot))
            group = groups.get(
                (source, slot), ("Other outputs", entry["type"], entry["format"])
            )
            target = (
                directory / "catalog" / entry["output"]
                if entry["output"] != "-"
                else None
            )
            yield (
                target,
                (
                    "Extracted",
                    *group,
                    source,
                    slot,
                    entry["format"] + " / " + entry["role"],
                ),
            )
    if remaining:
        raise ValueError(f"{len(remaining)} missing slots")


def prepared(directory):
    index = json.loads((directory / "prepared.json").read_text())
    files = {}
    folders = {}
    for kind, records in index.items():
        if not isinstance(records, list):
            continue
        for record in records:
            info = (kind, record["id"], record.get("source", ""))
            for key in ("path", "json", "sidecar", "layout", "ramp"):
                if record.get(key):
                    path = Path(record[key])
                    # The preparation manifest may refer to a previous workspace.
                    if directory.name in path.parts:
                        local = directory.joinpath(
                            *path.parts[path.parts.index(directory.name) + 1 :]
                        )
                        files[local] = info
                        if kind == "banks":
                            folders[local.parent] = info
            if "frames_dir" in record:
                folders[
                    directory
                    / "sprites"
                    / record["bank"]
                    / Path(record["frames_dir"]).name
                ] = info
    for path in sorted(directory.rglob("*")):
        if path.is_file():
            group = path.relative_to(directory).parts[0]
            info = files.get(path) or next(
                (folders[p] for p in path.parents if p in folders),
                ("Other", path.stem, ""),
            )
            yield (
                path,
                (
                    "Prepared",
                    group if path.parent != directory else "Metadata",
                    *info,
                    "",
                    path.suffix[1:],
                ),
            )


def inventory(root):
    legacy = root / "work/t1-extracted"
    seen = set()
    for path, metadata in extracted(legacy):
        if path:
            seen.add(path)
        yield path, metadata
    for path in sorted(legacy.rglob("*")):
        if path not in seen and path.is_file():
            disc = path.is_relative_to(legacy / "disc")
            yield (
                path,
                (
                    "Disc" if disc else "Extracted",
                    "Original files" if disc else "Metadata",
                    path.parent.name,
                    path.name,
                    "",
                    "",
                    path.suffix[1:],
                ),
            )
    yield from prepared(root / "work/t2-prepared")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    root = parser.parse_args().root.resolve()
    rows = []
    for path, metadata in inventory(root):
        rows.append(
            [
                *metadata,
                str(path.relative_to(root)) if path else "",
                path.stat().st_size if path else 0,
            ]
        )
    rows.sort()
    out = root / "catalog"
    out.mkdir(exist_ok=True)
    with (out / "inventory.csv").open("w", newline="") as stream:
        writer = csv.writer(stream)
        writer.writerow(FIELDS)
        writer.writerows(rows)
    (out / "files.js").write_text(
        "const files=" + json.dumps(rows, separators=(",", ":")) + ";"
    )
    shutil.copyfile(Path(__file__).parent / "web/catalog.html", out / "index.html")
    print(len(rows), "records,", sum(bool(row[7]) for row in rows), "files")


if __name__ == "__main__":
    main()
