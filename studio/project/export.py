"""Portable project and runtime exports, with each texture pack processed once."""

import json
import re
import shutil
import tempfile
from collections import defaultdict
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

from ..import_image import paint
from ..styles import EDITIONS, edition_root
from ..textures import cook, dimensions, edit_png
from . import mix
from .portable import decorate, filename


def add_file(bundle, file, name):
    info = ZipInfo(name)
    info.external_attr = 0o100644 << 16
    if file.suffix in {
        ".txt",
        ".json",
        ".toml",
        ".csv",
        ".xml",
        ".lua",
        ".glsl",
        ".wav",
    }:
        info.compress_type = ZIP_DEFLATED
    with (
        file.open("rb") as src,
        bundle.open(info, "w", force_zip64=file.stat().st_size >= 2**31) as dest,
    ):
        shutil.copyfileobj(src, dest, length=1024**2)


def manifest(bundle, metadata):
    payload = json.dumps(metadata, ensure_ascii=False, indent=2, sort_keys=True) + "\n"
    bundle.writestr(ZipInfo("project.json"), payload.encode())


def editable(store, selected, target):
    entries = []
    objects = set()
    with ZipFile(target, "x") as bundle:
        for item in selected:
            identity = item["id"]
            versions = []
            for row in store.db.execute(
                "SELECT * FROM versions WHERE id=? ORDER BY version", (identity,)
            ):
                name = row["file"]
                if name not in objects:
                    path = store.path(name)
                    if mix.digest(path) != path.stem:
                        raise ValueError(f"Damaged project object {name}")
                    add_file(bundle, path, "objects/" + name)
                    objects.add(name)
                versions.append(
                    {k: row[k] for k in ("version", "file", "method", "input", "bytes")}
                )
            filename(item["name"])
            entries.append(
                {k: item[k] for k in ("id", "name", "kind", "key")}
                | {"versions": versions}
                | ({"archived": True} if item["removed"] else {})
            )
        manifest(bundle, decorate(store, entries))


def owners(root, edition, keys):
    if edition not in EDITIONS:
        raise ValueError("Unknown edition")
    for key in keys:
        dimensions(key)
    rows = mix.catalog(root, edition)
    table = {}
    for part, row in rows.items():
        for key in keys.intersection(row["textures"]):
            table[key] = (part, row)
    if table.keys() != keys:
        raise ValueError("Choose a key from the installed texture catalog")
    return table


def group(root, key):
    return owners(root, "faithful", {key})[key][0].split("-")[0] if key else ""


def _sources(root, edition, table, jobs):
    for name, keys in jobs.items():
        path = edition_root(root, edition) / "packs" / name
        row = table[keys[0]][1]
        if (
            not re.fullmatch(r"[a-z0-9-]+\.(?:zip|pk4)", name)
            or path.resolve() != path.absolute()
            or path.stat().st_size != row["bytes"]
            or mix.digest(path) != row["sha256"]
        ):
            raise ValueError("Invalid source pack. Verify the installed edition.")
        yield path, keys


def _draws(sources, files, edits):
    from .subset import layers

    for path, keys in sources:
        with ZipFile(path) as archive:
            names = set(archive.namelist())
            for key in keys:
                image = paint(archive, key, files[key], edits)
                render = edit_png(image, layer="render", optimize=True)
                yield key, path.name, layers(archive, names, key, render)


def runtime(root, edition, files, target, *, exact=False):
    if not files:
        raise ValueError("Bind artwork to a texture before building a runtime ZIP")
    table = owners(root, edition, set(files))
    jobs = defaultdict(list)
    for key in sorted(files):
        jobs[table[key][1]["file"]].append(key)
    sources = _sources(root, edition, table, jobs)
    metadata = {"version": 1, "edition": edition, "owners": dict(jobs)}
    with tempfile.TemporaryDirectory() as work:
        source, edits, packs = (Path(work) / x for x in ("owners", "edits", "result"))
        if exact:
            from .subset import write_parts

            with ZipFile(target, "x") as bundle:
                selected, _ = write_parts(
                    bundle,
                    Path(work),
                    f"project-{edition}",
                    _draws(sources, files, edits),
                )
                manifest(bundle, metadata | {"scope": "exact", "keys": selected})
            return target
        source.mkdir()
        for path, keys in sources:
            mix.link(path, source / path.name)
            with ZipFile(path) as archive:
                for key in keys:
                    paint(archive, key, files[key], edits)
        cook(source, edits, packs, optimize=True, changed_only=True)
        with ZipFile(target, "x") as bundle:
            for path in sorted(packs.iterdir()):
                add_file(
                    bundle,
                    path,
                    "mods/" + path.name
                    if path.suffix.lower() in (".zip", ".pk4")
                    else path.name,
                )
            manifest(bundle, metadata)
    return target


def export(store, root, args):
    include_archived = getattr(args, "include_archived", False)
    exact = getattr(args, "exact", False)
    if exact and not args.runtime:
        raise ValueError("Exact texture selection requires a runtime ZIP")
    if include_archived and args.runtime:
        raise ValueError("Archived items are only supported in source ZIPs")
    chosen = set(args.id or ())
    selected = [
        item
        for item in store.items()
        if (include_archived or not item["removed"])
        and (not chosen or item["id"] in chosen)
    ]
    if not selected or (chosen and len(chosen) != len(selected)):
        raise ValueError("Select active project files")
    if expected := getattr(args, "expect", None):
        current = {f"{i['id']}:{i['version']}:{i['key']}" for i in selected}
        if current != set(expected) or len(expected) != len(current):
            raise ValueError("Project selection changed. Refresh and pin it again.")
    dest = args.path.absolute()
    if dest.exists() or dest.is_symlink() or dest.suffix.lower() != ".zip":
        raise ValueError("Choose a new ZIP filename")
    dest.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=dest.parent) as work:
        staged = Path(work) / "portable.zip"
        if args.runtime:
            files = {}
            for item in selected:
                key = item["key"]
                if not key:
                    if chosen:
                        raise ValueError("Bind the selected item to a texture first")
                    continue
                if key in files:
                    raise ValueError(
                        f"Two active items target {key}. Select one or archive a duplicate."
                    )
                path = Path(item["path"])
                if mix.digest(path) != path.stem:
                    raise ValueError("Project artwork changed outside the workspace")
                files[key] = path
            runtime(root, args.edition, files, staged, exact=exact)
        else:
            editable(store, selected, staged)
        mix.link(staged, dest)
    return str(dest)
