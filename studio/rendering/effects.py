"""Publish just the selected spell pages, replay images and inventory artwork."""

import argparse
import hashlib
import json
import re
import shutil
from pathlib import Path

from PIL import Image, features

from pack_writer import resolve_pack

from ..artwork.item_originals import originals
from ..paths import STUDIO_DIR
from ..project import indexes
from .cast_media import effect_frames, preview_record
from .clips import fingerprint

SPELL = r"textures/[a-f0-9]{64}/(?:palette-[0-9]{2}|[48]bit-[a-f0-9]{64})\.png"
CAST = r"images/[0-9]{3}\.png"
ITEM = r"[0-4]/[1-9][0-9]?\.png"


def copy_images(src, dst, names, pattern):
    for name in sorted(set(names)):
        source = src / name
        if not re.fullmatch(pattern, name) or source.resolve() != source.absolute():
            raise ValueError(f"Invalid image reference {name}")
        target = dst / name
        target.parent.mkdir(parents=True, exist_ok=True)
        if src != dst and not (target.exists() and target.samefile(source)):
            shutil.copyfile(source, target)


def index(dst, data):
    dst.mkdir(parents=True, exist_ok=True)
    metadata = json.dumps(
        data, separators=(",", ":"), ensure_ascii=False, allow_nan=False
    )
    if re.search(r'"(?:/|[A-Za-z]:[\\/]|\\\\|~/)|/(?:home|Users|tmp)/', metadata):
        raise ValueError("Private path in effect metadata")
    indexes.write_serialized(dst / "index.json", metadata)


def copy_clip(source, target, expected):
    if source.resolve() != source.absolute():
        raise ValueError(f"Invalid recording path {source}")
    with source.open("rb") as stream:
        if hashlib.file_digest(stream, "sha256").hexdigest() != expected:
            raise ValueError(f"Recording changed after verification {source}")
    target.parent.mkdir(parents=True, exist_ok=True)
    if target.exists() and target.samefile(source):
        return
    temp = target.with_suffix(".tmp")
    try:
        try:
            temp.hardlink_to(source)
        except OSError:
            shutil.copyfile(source, temp)
        temp.replace(target)
    finally:
        temp.unlink(missing_ok=True)


def recordings(source, output, casts):
    for row in casts["casts"]:
        name = f"{row['id']:03}"
        if not re.fullmatch(r"[0-9]{3}", name):
            raise ValueError("Invalid cast ID")
        variants, previews, posters = {}, {}, {}
        proof = None
        timing = ("firstTick", "fps", "stride", "frames")
        for variant in ("original", "revamp"):
            path = (
                Path(name + ".webm")
                if variant == "original"
                else Path(variant) / (name + ".webm")
            )
            metadata = (source / path).with_suffix(".json")
            if not metadata.is_file():
                break
            data = json.loads(metadata.read_text())
            if any(row[k] != data[k] for k in ("archive", "loaded", "tick", "id")):
                raise ValueError(f"Stale cast recording {name}")
            if "proof" in row and data.get("proof") != row["proof"]:
                raise ValueError(f"Different action in cast {name}")
            if "proof" in row or "checksum" in data:
                body = {k: v for k, v in data.items() if k != "checksum"}
                if data.get("checksum") != fingerprint(body):
                    raise ValueError(f"Damaged cast metadata {name}")
            if proof and any(proof[k] != data[k] for k in (*timing, "pcm", "events")):
                raise ValueError(f"Mismatched replay timing or audio for {name}")
            proof = data
            copy_clip(source / path, output / path, data["sha256"])
            variants[variant] = "clips/" + path.as_posix()
            poster = path.with_suffix(".png")
            copy_clip(source / poster, output / poster, data["image"])
            posters[variant] = "clips/" + poster.as_posix()
            if preview := preview_record(source / path, data):
                compact = path.with_suffix(".mp4")
                copy_clip(source / compact, output / compact, preview["sha256"])
                previews[variant] = "clips/" + compact.as_posix()
        if variants:
            row.update({k: proof[k] for k in timing})
            row.update(
                clip=variants["original"],
                variants=variants,
                posters=posters,
                previews=previews,
                effectFrames=effect_frames(proof),
            )


def thumbnails(folder: Path, casts: dict):
    """Derive list thumbnails from the verified native stills, never the masters."""
    if not features.check("webp"):
        return
    target = folder / "thumbs"
    target.mkdir(parents=True, exist_ok=True)
    for row in casts["casts"]:
        source = folder / row["path"]
        if not re.fullmatch(CAST, row["path"]) or source.resolve() != source.absolute():
            raise ValueError(f"Invalid cast image {row['path']}")
        path = target / (source.stem + ".webp")
        with Image.open(source) as image:
            image.thumbnail((96, 72), Image.Resampling.LANCZOS)
            temp = path.with_suffix(".tmp")
            image.save(temp, format="WEBP", quality=88)
            temp.replace(path)
        row["thumbnail"] = "thumbs/" + path.name


def publish_casts(root, validation):
    src = validation / "casts"
    casts = {"version": 1, "casts": [], "missing": [], "notes": []}
    if (src / "index.json").is_file():
        casts = json.loads((src / "index.json").read_text())
        copy_images(src, root / "casts", [c["path"] for c in casts["casts"]], CAST)
        recordings(validation / "clips", root / "casts/clips", casts)
        thumbnails(root / "casts", casts)
    index(root / "casts", casts)
    return len(casts["casts"])


def publish(root, validation, *, recordings_root=None, art_only=False):
    src = validation / "spells"
    spells = json.loads((src / "index.json").read_text())
    pages = [tex for row in spells["effects"] for tex in row["textures"]]
    names = [view["path"] for tex in pages for view in (tex, *tex["views"])]
    copy_images(src, root / "spells", names, SPELL)
    index(root / "spells", spells)

    count = None if art_only else publish_casts(root, recordings_root or validation)

    dst = root / "items"
    rows = json.loads((dst / "index.json").read_text())
    paths = originals(root, dst)
    faithful = validation / "icon-fidelity"
    addon = resolve_pack(faithful, "faithful-items")
    if addon.is_file():
        sheet = (STUDIO_DIR / "art") / "items-fidelity.svg"
        (dst / "source").mkdir(exist_ok=True)
        shutil.copyfile(sheet, dst / "source" / sheet.name)
        copy_images(
            faithful / "items",
            dst / "faithful",
            [f"{r['category']}/{r['id']}.png" for r in rows],
            ITEM,
        )
        (root / "addons").mkdir(exist_ok=True)
        for folder in (dst, root / "addons"):
            shutil.copyfile(addon, folder / addon.name)
    for row in rows:
        row["original"] = paths[f"{row['category']}/{row['id']}"]
        if addon.is_file():
            row["faithful"] = f"faithful/{row['category']}/{row['id']}.png"
    index(dst, rows)
    return len(set(names)), count, len(rows)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--validation", type=Path, default=Path("build/validation"))
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument(
        "--recordings",
        type=Path,
        help="Separate capture folder with casts/, clips/ and optional draws/",
    )
    mode.add_argument(
        "--art-only", action="store_true", help="Leave installed recordings unchanged"
    )
    args = parser.parse_args()
    root = args.root.resolve()
    captures = args.recordings.resolve() if args.recordings else None
    if captures:
        if not (captures / "casts/index.json").is_file():
            parser.error("Choose a folder with a verified casts/index.json")
        if (captures / "draws/index.json").is_file():
            from .spell_draws import install

            print(install(root, captures / "draws"))
    pages, casts, items = publish(
        root,
        args.validation.resolve(),
        recordings_root=captures,
        art_only=args.art_only,
    )
    playback = "recordings unchanged" if casts is None else f"{casts} casts"
    print(f"{pages} source pages, {playback} and {items} item comparisons")


if __name__ == "__main__":
    main()
