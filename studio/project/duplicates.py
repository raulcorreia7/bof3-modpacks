"""Find reusable source assets without merging edits, packs or runtime keys."""

import argparse
import csv
import hashlib
import json
import os
import re
import tempfile
import wave
from collections import Counter, defaultdict
from dataclasses import dataclass
from functools import cache
from io import BytesIO, StringIO, TextIOWrapper
from pathlib import Path

import numpy as np
from PIL import Image

from .. import audio, paths
from ..app_catalog import LABEL, PACK, SHEET
from ..sources import dimensions, load_prepared, load_sources
from ..textures import checked_file
from .regroup import publish

PREPARED = re.compile(
    r"work/t2-prepared/(?:"
    r"sprites/\w+/(?:s\d+_frames/\d+\.png|s\d+\.(?:png|json))|"
    r"audio/(?:(?:xa-cues/(?:BMAG_XA|SCE_XA)|music/BGM|movie|cdda)/[a-z0-9_-]+|banks/[a-z0-9_]+/samples/vag[0-9]{3})\.wav|"
    r"audio/(?:music/BGM/[a-z0-9_-]+\.(?:mid|sf2|seq\.json)|banks/[a-z0-9_]+/bank\.(?:sf2|vab\.json)|"
    r"(?:catalog|music/index|cdda/track02|movie/capcom30)\.json|xa-cues/(?:BMAG_XA|SCE_XA)/[a-z0-9_-]+\.cue\.json)|"
    r"ui/fonts/(?:ascii|digits|message|small)\.(?:bdf|fnt|h)|style_anchor\.png|fmv/capcom30\.(?:mkv|str\.json)|"
    r"(?:terrain|sprites|portraits|vfx|ui)/(?:[\w-]+/)*[\w-]+\.gpl|"
    r"(?:terrain|ui|vfx)/(?:[\w-]+/)*[\w-]+\.json|portraits/\w+/sheet\.json|"
    r"meshes/world\d+_area\d+\.(?:area|layout)\.json|"
    r"meshes/world\d+_area\d+\.glb|"
    r"data/(?:tables|encounters)/[\w-]+\.json|"
    r"messages/[\w-]+\.json|"
    r"(?:terrain|palettes|ui|portraits|vfx)/(?:[\w-]+/)*[\w-]+\.png)"
)


def public_catalog(root, javascript):
    # Rebuild both indexes from the public subset. The originals include disc files.
    path = checked_file(root, root / "catalog/inventory.csv")

    # A sprite sheet may have thousands of frames. Check each local directory
    # once per export and never follow a link through a prepared asset folder.
    @cache
    def names(parent):
        folder = root / parent
        if folder.resolve() != folder or not folder.is_dir():
            return set()
        with os.scandir(folder) as files:
            return {f.name for f in files if f.is_file(follow_symlinks=False)}

    def available(rows):
        for row in rows:
            if len(row) == 9 and row[0] == "Prepared" and PREPARED.fullmatch(row[7]):
                parent, name = row[7].rsplit("/", 1)
                if name in names(parent):
                    if javascript:
                        row[-1] = int(row[-1])
                    yield row

    with path.open(newline="", encoding="utf-8") as source:
        reader = csv.reader(source)
        header = next(reader)
        if javascript:
            rows = json.dumps(list(available(reader)), separators=(",", ":"))
            return ("const files=" + rows + ";").encode()
        output = StringIO()
        writer = csv.writer(output)
        writer.writerow(header)
        writer.writerows(available(reader))
        return output.getvalue().encode()


SCHEMA = "bof3-duplicates-v1"
SECTIONS = {
    "textures": "Textures",
    "cells": "Sprite cells",
    "animations": "Animations",
    "audio": "Audio",
    "files": "Prepared files",
}
KINDS = ("palette", "exact", "display", "shape")


@dataclass(slots=True)
class Signature:
    exact: bytes
    width: int = 0
    height: int = 0
    display: bytes = b""
    palette: bytes = b""
    shape: bytes = b""
    rgb: bytes = b""


@dataclass(slots=True)
class Item:
    id: str
    label: str
    path: str
    signature: Signature


def digest(*blocks):
    result = hashlib.sha256()
    for block in blocks:
        result.update(block)
    return result.digest()


def signature(size, rgba, *, blend=b"", timeline=()):
    """Keep the transparency plane independent of the RGB equivalence classes."""
    layout = json.dumps([*size, timeline], separators=(",", ":")).encode()
    alpha = rgba[3::4]
    pixels_hash = digest(layout, rgba)
    exact = digest(pixels_hash, blend) if blend else pixels_hash
    display = pixels_hash if blend else b""
    mask = digest(layout, alpha, blend)
    shape = mask if 0 in alpha and any(alpha) else b""
    pixels = np.frombuffer(rgba, "<u4")
    visible = pixels >= 1 << 24
    colors = pixels[visible] & 0xFFFFFF
    if not colors.size:
        return Signature(exact, *size, display)

    # The first position of a color is invariant under every bijective palette
    # swap. One pass over a whole clip forbids inconsistent frame-by-frame maps.
    unique, first, inverse = np.unique(colors, return_index=True, return_inverse=True)
    ordered = unique[first.argsort()].astype("<u4", copy=False)
    rgb = ordered.view(np.uint8).reshape(-1, 4)[:, :3].tobytes()
    # With no repeated color, any rearrangement of the pixels would qualify.
    # Completely flat, opaque fills have no identifying silhouette either.
    pattern = b""
    if unique.size < colors.size and (unique.size > 1 or shape):
        indices = first[inverse].astype("<u4")
        pattern = digest(mask, pixels[~visible], indices)
    return Signature(exact, *size, display, pattern, shape, rgb)


def label(value, fallback):
    if (
        isinstance(value, str)
        and len(value) <= 160
        and value[:1].isalnum()
        and LABEL.fullmatch(value.replace("#", ""))
    ):
        return value
    return fallback


def read(root, name):
    return json.loads(checked_file(root, root / name).read_bytes())


def owners(root):
    file = "bindings/index.json"
    if not (root / file).is_file():
        return {}
    index = read(root, file)
    names = defaultdict(set)
    for entry in index["sets"]:
        if entry["kind"] in ("Character", "Portrait", "Icon", "Spell", "Letter"):
            name = label(entry["name"], entry["kind"])
            for i in entry["keys"]:
                names[index["keys"][i]].add(name)
    return {
        k: min(v) + (f" +{len(v) - 1}" if len(v) > 1 else "") for k, v in names.items()
    }


def textures(root):
    records = read(root, "originals/textures.json")
    if not records:
        return
    names = owners(root)
    captures = load_sources(checked_file(root, root / "sources.json"))
    for record in records:
        key, pack = record["id"], record["pack"]
        size = dimensions(key)
        if not PACK.fullmatch(pack) or size != (record["width"], record["height"]):
            raise ValueError(f"Invalid texture record: {key}")
        path = captures.get(key)
        if not path or path.name != f"{key}.bin":
            raise ValueError(f"Missing render source: {key}")
        raw = checked_file(root / "work/render", path).read_bytes()
        if (
            len(raw) != 4 * size[0] * size[1]
            or digest(raw).hex() != record["source_sha256"]
        ):
            raise ValueError(f"Render source changed: {key}")
        file = f"originals/{pack}/{key}.png"
        with Image.open(checked_file(root, root / file), formats=("PNG",)) as image:
            if image.size != size or image.is_animated:
                raise ValueError(f"Invalid texture PNG: {key}")
            rgba = image.convert("RGBA").tobytes()
        # The PNG stores coverage. Only the original runtime draw retains STP.
        expected = bytearray(raw)
        coverage = np.frombuffer(raw, "<u4") != 0
        expected[3::4] = (coverage.astype(np.uint8) * 255).tobytes()
        if expected != rgba:
            raise ValueError(f"Original PNG differs from render source: {key}")
        group = pack.split("-")[1].title()
        name = f"{group} · {names[key]}" if key in names else group
        yield Item(key, name, file, signature(size, rgba, blend=raw[3::4]))


def sprite_frames(root, folder, frames, name):
    bank, section = folder.rsplit("-s", 1)
    data = []
    for i, frame in enumerate(frames):
        file = f"work/t2-prepared/sprites/{bank}/s{section}_frames/{i:04}.png"
        with Image.open(checked_file(root, root / file), formats=("PNG",)) as image:
            if image.is_animated:
                raise ValueError(f"Animated source frame: {file}")
            rgba = image.convert("RGBA")
        box = rgba.getbbox() or (0, 0, *rgba.size)
        crop = rgba.crop(box)
        pixels = crop.tobytes()
        cell = Item(
            f"{folder}#{i}", f"{name} · Frame {i}", file, signature(crop.size, pixels)
        )
        data.append((cell, pixels, (*rgba.size, *box, frame["duration"])))
    return data


def sprites(root, sources):
    if not sources:
        return [], []
    names = {}
    if (root / "characters.json").is_file():
        names = read(root, "characters.json")["sheets"]
    cells, clips = [], []
    for source in sources:
        bank, section = source["bank"], source["section"]
        folder = f"{bank}-s{section}"
        if not SHEET.fullmatch(folder):
            raise ValueError("Invalid sprite bank")
        sheet = names.get(folder, {})
        name = label(sheet.get("character"), folder)
        meta = read(root, f"work/t2-prepared/sprites/{bank}/s{section}.json")
        if source.get("frame_count", len(meta["frames"])) != len(meta["frames"]):
            raise ValueError(f"Stale frame count: {folder}")
        frames = sprite_frames(root, folder, meta["frames"], name)
        cells.extend(cell for cell, _, _ in frames)
        for i, tag in enumerate(meta["meta"]["frameTags"]):
            start, end = tag["from"], tag["to"]
            loop = tag.get("loopFrom", start)
            if not 0 <= start <= loop <= end < len(frames):
                raise ValueError(f"Invalid animation range: {folder}#{i}")
            selected = frames[start : end + 1]
            timeline = (
                tag["direction"],
                loop - start,
                [placement for _, _, placement in selected],
            )
            pixels = b"".join(frame for _, frame, _ in selected)
            size = selected[0][2][:2]
            title = tag.get("name")
            if i < len(sheet.get("animations", [])):
                title = sheet["animations"][i].get("name")
            description = label(title, f"Animation {i}")
            clips.append(
                Item(
                    f"{folder}#{i}",
                    f"{name} · {description}",
                    selected[0][0].path,
                    signature(size, pixels, timeline=timeline),
                )
            )
    return cells, clips


def pcm(path, loop):
    with wave.open(str(path)) as clip:
        layout = (
            clip.getnchannels(),
            clip.getsampwidth(),
            clip.getframerate(),
            clip.getnframes(),
            loop,
        )
        if loop and not 0 <= loop[0] < loop[1] <= clip.getnframes():
            raise ValueError(f"Invalid sample loop in {path.name}")
        result = hashlib.sha256(json.dumps(layout).encode())
        total = 0
        while block := clip.readframes(262144):
            total += len(block)
            result.update(block)
        if total != clip.getnframes() * clip.getnchannels() * clip.getsampwidth():
            raise ValueError(f"Truncated audio: {path.name}")
    return Signature(result.digest())


def recordings(root, prepared):
    tracks = prepared.get("audio", []) + prepared.get("banks", [])
    if not tracks:
        return
    directory = root / "work/t2-prepared/audio"
    if (directory / "catalog.json").exists():
        checked_file(root, directory / "catalog.json")
    for record in tracks:
        checked_file(directory, Path(record["path"]))
        if record.get("sidecar"):
            checked_file(directory, Path(record["sidecar"]))
    loops = audio.markers(prepared, optional=True)
    for track in audio.public_tracks(prepared, directory, {}):
        path = checked_file(root, directory / track["wav"])
        public = path.relative_to(root).as_posix()
        if not PREPARED.fullmatch(public):
            raise ValueError("Unexpected prepared audio path")
        key = track["id"]
        name = label(track["title"], path.stem)
        text = f"{track['group']} · {name}"
        yield Item(key, text, public, pcm(path, loops.get(key)))


def files(root):
    # Reuse the server's exact allowlist. Disc archives, private slots, and
    # aliases pointing out of the prepared tree never enter the report.
    records = TextIOWrapper(BytesIO(public_catalog(root, False)), encoding="utf-8")
    with records:
        rows = csv.reader(records)
        next(rows)
        entries = [(row[7], int(row[8])) for row in rows]
    sizes = Counter(size for _, size in entries)
    for file, size in entries:
        path = checked_file(root, root / file)
        if path.stat().st_size != size:
            raise ValueError(f"Stale file inventory: {file}")
        key = b""
        if sizes[size] > 1:
            with path.open("rb") as stream:
                key = hashlib.file_digest(stream, "sha256").digest()
        yield Item(file, f"Prepared · {path.name}", "", Signature(key))


def matches(rows, kind):
    groups = defaultdict(list)
    seen = set()
    for i, row in enumerate(rows):
        proof = row.signature
        key = getattr(proof, kind)
        if not key:
            continue
        # A shape match needs distinct patterns, a swap needs distinct colors.
        # Every alias remains available in its stronger group.
        if kind != "exact":
            same = (proof.palette if kind == "shape" else b"") or proof.exact
            if same in seen:
                continue
            seen.add(same)
        groups[key].append(i)

    def priority(ids):
        first = rows[ids[0]]
        proof = first.signature
        # Promote larger illustrated examples before small, single-color tiles.
        if kind == "palette":
            return (
                min(proof.width, proof.height) >= 16 and len(proof.rgb) >= 24,
                len(ids),
                len(proof.rgb),
            )
        return (len(ids),)

    return sorted(
        (ids for ids in groups.values() if len(ids) > 1), key=priority, reverse=True
    )


def swatches(items, rows):
    colors = np.frombuffer(b"".join(row.signature.rgb for row in rows), np.uint8)
    samples = colors.reshape(len(rows), -1, 3)
    changed = np.flatnonzero((samples[1:] != samples[:1]).any(axis=(0, 2)))[:12]
    for item, pixels in zip(items, samples[:, changed], strict=True):
        item["swatches"] = [color.tobytes().hex().upper() for color in pixels]


def group(kind, rows, items, indices):
    members = []
    for row in rows:
        if row.id not in indices:
            indices[row.id] = len(items)
            items.append({"id": row.id, "label": row.label, "path": row.path})
        members.append(indices[row.id])
    if kind == "palette":
        swatches([items[i] for i in members], rows)
    proof = rows[0].signature
    return {
        "kind": kind,
        "members": members,
        "colors": len(proof.rgb) // 3 if kind != "shape" else 0,
        "width": proof.width,
        "height": proof.height,
    }


def export_rows(number, match, rows):
    for row in rows:
        rgb = row.signature.rgb if match["kind"] == "palette" else b""
        ordered = " ".join(
            "#" + rgb[i : i + 3].hex().upper() for i in range(0, len(rgb), 3)
        )
        yield (
            number,
            match["kind"],
            row.id,
            row.label,
            row.path,
            match["width"],
            match["height"],
            match["colors"],
            ordered,
        )


def section(folder, name, entries):
    rows = sorted(entries, key=lambda row: row.id)
    if len({r.id for r in rows}) != len(rows):
        raise ValueError(f"Duplicate source ID in {name}")
    stats = {"id": name, "label": SECTIONS[name], "total": len(rows)}
    items, groups, indices = [], [], {}
    with (folder / f"{name}.csv").open("w", encoding="utf-8", newline="") as stream:
        writer = csv.writer(stream)
        writer.writerow(
            (
                "group",
                "kind",
                "id",
                "label",
                "path",
                "width",
                "height",
                "colors",
                "corresponding_rgb",
            )
        )
        for kind in KINDS:
            buckets = matches(rows, kind)
            stats[kind] = len(buckets)
            for ids in buckets:
                selected = [rows[i] for i in ids]
                match = group(kind, selected, items, indices)
                groups.append(match)
                writer.writerows(export_rows(len(groups), match, selected))
    write_json(
        folder / f"{name}.json", {"version": 1, "items": items, "groups": groups}
    )
    stats["matched"] = len(items)
    return stats


def write_json(path, data):
    path.write_text(
        json.dumps(data, ensure_ascii=False, separators=(",", ":")), encoding="utf-8"
    )


def sections(root, folder):
    textures_file = root / "originals/textures.json"
    yield section(folder, "textures", textures(root) if textures_file.is_file() else [])
    directory = root / "work/t2-prepared"
    prepared = {}
    if (directory / "prepared.json").is_file():
        checked_file(root, directory / "prepared.json")
        prepared = load_prepared(directory, "audio", "banks")
    cells, clips = sprites(root, prepared.get("sprites", []))
    yield section(folder, "cells", cells)
    yield section(folder, "animations", clips)
    prepared.setdefault("audio", [])
    yield section(folder, "audio", recordings(root, prepared))
    inventory = root / "catalog/inventory.csv"
    yield section(folder, "files", files(root) if inventory.is_file() else [])


def build(root, out=None):
    root = root.expanduser().resolve(strict=True)
    out = out.expanduser().absolute() if out else root / "duplicates"
    if out.resolve() != out:
        raise ValueError("Report output cannot contain symlinks")
    index = out / "index.json"
    targets = [
        out / f"{name}.{ext}" for name in SECTIONS for ext in ("json", "csv")
    ] + [index]
    if any(p.is_symlink() or (p.exists() and not p.is_file()) for p in targets):
        raise ValueError("Invalid report output")
    if any(p.exists() for p in targets) and (
        not index.is_file() or read(out, "index.json").get("schema") != SCHEMA
    ):
        raise FileExistsError("Choose a separate report output directory")
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out) as directory:
        stage = Path(directory)
        available = [row for row in sections(root, stage) if row["total"]]
        if not available:
            raise ValueError("No source assets to compare")
        report = {"schema": SCHEMA, "version": 1, "sections": available}
        write_json(stage / "index.json", report)
        for part in stage.iterdir():
            part.chmod(0o600)
        publish(out, stage, targets, [])
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path, nargs="?", default=paths.studio_root())
    parser.add_argument(
        "--out", type=Path, help="Report directory (default ROOT/duplicates)"
    )
    args = parser.parse_args()
    report = build(args.root, args.out)
    for row in report["sections"]:
        counts = ", ".join(f"{row[k]:,} {k}" for k in KINDS)
        print(f"{row['label']} · {row['total']:,} scanned · {counts}")


if __name__ == "__main__":
    main()
