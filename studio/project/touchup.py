"""Edit selected 4× textures in a PNG editor and build a standalone Enhanced pack."""

import argparse
import json
import re
import shutil
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
from zipfile import BadZipFile, ZipFile

from PIL import Image

from pack_writer import write_pack
from texture_pack import MAX_PACK_BYTES

from ..artwork.items import cutout
from ..paths import studio_root
from ..preview import preview_alpha
from ..processing.reconstruct import edge_colors
from ..styles import EDITIONS, edition_root
from ..textures import dimensions, edit_png
from ..verify import verify_pack
from ..workflows import png
from . import mix


def _fingerprint(image):
    # Some editors clear invisible RGB even if no visible pixels changed.
    alpha = image.getchannel("A")
    clean = image.copy()
    clean.paste((0, 0, 0, 0), mask=alpha.point(lambda x: 255 if not x else 0))
    return sha256(clean.tobytes()).hexdigest(), sha256(alpha.tobytes()).hexdigest()


def _master(path, key, *, transparent=False):
    size = tuple(4 * n for n in dimensions(key))
    with Image.open(path, formats=("PNG",)) as image:
        if image.is_animated or image.size != size:
            raise ValueError(f"{path} requires one {size[0]} × {size[1]} PNG frame")
        if (
            transparent
            and "A" not in image.getbands()
            and "transparency" not in image.info
        ):
            raise ValueError(f"{path} lost its alpha channel. Export RGBA.")
        return image.convert("RGBA")


def _export_key(folder, archive, names, key, source, icons):
    name = f"{key}.png"
    reference = folder / "reference" / name
    shutil.copyfile(source, reference)
    mask = f"media/coverage/{name}"
    light = f"media/brightmaps/{name}"
    painted = icons is not None and (icons / "masters" / name).is_file()
    if painted:
        image = _master(icons / "masters" / name, key)
    else:
        with archive.open(f"media/render/{name}") as stream:
            image = _master(stream, key)
        if mask in names:
            with archive.open(mask) as stream, Image.open(stream) as coverage:
                image.putalpha(coverage)
        else:
            image.putalpha(preview_alpha(archive, key, reference, image.size))
    image.save(folder / name)
    pixels, alpha = _fingerprint(image)
    info = {
        "pixels": pixels,
        "alpha": alpha,
        "transparent": image.getchannel("A").getextrema()[0] < 255,
        "master": painted,
    }
    if not painted and mask in names:
        (folder / "reference/coverage" / name).write_bytes(archive.read(mask))
        info["coverage"] = True
    if light in names:
        path = folder / "brightmaps" / name
        path.write_bytes(archive.read(light))
        info["brightmap"] = mix.digest(path)
    return info


def export(root, folder, keys, *, edition="revamp", icons=None, groups=()):
    if edition not in EDITIONS or folder.exists():
        raise ValueError("Choose an installed edition and an unused folder")
    selected = set(keys)
    if icons and not selected and not groups:
        selected.update(p.stem for p in (icons / "masters").glob("*.png"))
    rows = mix.catalog(root.resolve(), edition)
    missing = set(groups) - {
        part.split("-")[0] for part, row in rows.items() if row["textures"]
    }
    if missing:
        raise ValueError(f"Unknown texture groups: {sorted(missing)}")
    jobs = {}
    for part, row in rows.items():
        if part.split("-")[0] in groups:
            selected.update(row["textures"])
        wanted = selected.intersection(row["textures"])
        if wanted:
            jobs[part] = sorted(wanted)
            selected.difference_update(wanted)
    if selected or not jobs:
        raise ValueError(
            f"Choose catalogued render keys or groups. Unmapped: {sorted(selected)}"
        )
    if icons and not (icons / "masters").is_dir():
        raise ValueError("Choose the icon_fidelity output folder containing masters/")
    folder.parent.mkdir(exist_ok=True, parents=True)
    metadata = {}
    with TemporaryDirectory(dir=folder.parent) as tmp:
        stage = Path(tmp)
        (stage / "reference/coverage").mkdir(parents=True)
        (stage / "brightmaps").mkdir()
        for part, wanted in jobs.items():
            path = edition_root(root, edition) / "packs" / rows[part]["file"]
            originals = root / "originals" / f"faithful-{part}"
            with ZipFile(path) as archive:
                names = set(archive.namelist())
                for key in wanted:
                    metadata[key] = _export_key(
                        stage, archive, names, key, originals / f"{key}.png", icons
                    )
        project = {"version": 1, "edition": edition, "textures": metadata}
        (stage / "touchup.json").write_text(json.dumps(project, indent=2) + "\n")
        stage.rename(folder)
    return sorted(metadata)


def _members(folder, key, row, include_all):
    name = f"{key}.png"
    image = _master(folder / name, key, transparent=row["transparent"])
    pixels, alpha = _fingerprint(image)
    light = folder / "brightmaps" / name
    light_hash = mix.digest(light) if light.exists() else None
    if row.get("brightmap") and not light_hash:
        raise ValueError(f"Missing brightmap {name}. Paint black to turn it off.")
    if (
        not include_all
        and pixels == row["pixels"]
        and light_hash == row.get("brightmap")
    ):
        return {}
    members = {}
    rgb = image.convert("RGB")
    if alpha != row["alpha"] or row["master"]:
        rgb = edge_colors(cutout(image))
        # Even an all-white edit may replace a cutout in the original game.
        members[f"media/coverage/{name}"] = png(image.getchannel("A"))
    elif row.get("coverage"):
        path = folder / "reference/coverage" / name
        with Image.open(path) as mask:
            if mask.mode != "L" or sha256(mask.tobytes()).hexdigest() != alpha:
                raise ValueError(f"Damaged original coverage for {key}")
        members[f"media/coverage/{name}"] = path.read_bytes()
    members[f"media/render/{name}"] = png(rgb)
    if light_hash:
        members[f"media/brightmaps/{name}"] = (
            light.read_bytes()
            if light_hash == row.get("brightmap")
            else edit_png(light, layer="brightmaps", optimize=True)
        )
    return members


def pack(folder, output, *, include_all=False):
    slug = output.stem
    if (
        output.suffix.lower() not in (".zip", ".pk4")
        or len(slug) > 128
        or not re.fullmatch(r"[a-z0-9]+(?:-[a-z0-9]+)*", slug)
    ):
        raise ValueError("Choose a lowercase pack name such as menu-polish.zip")
    project = json.loads((folder / "touchup.json").read_text())
    if not isinstance(project, dict) or project.get("version") != 1:
        raise ValueError("Unsupported touch-up project")
    rows = project.get("textures")
    if not isinstance(rows, dict) or not all(
        isinstance(row, dict) for row in rows.values()
    ):
        raise ValueError("Unsupported touch-up project")
    for path in [*folder.glob("*.png"), *(folder / "brightmaps").glob("*.png")]:
        if path.stem not in rows:
            raise ValueError(f"Unmapped PNG {path.name}")
    manifest = f'api_version = 1\nid = "{slug}"\nname = "{slug.replace("-", " ").title()}"\ntextures = true\n'
    entries = {"mod.toml": manifest.encode()}
    keys = []
    size = len(entries["mod.toml"])
    for key, row in sorted(rows.items()):
        members = _members(folder, key, row, include_all)
        if members:
            entries.update(members)
            keys.append(key)
            size += sum(map(len, members.values()))
        if size > MAX_PACK_BYTES or len(entries) > 1024:
            raise ValueError(
                "Exceeded Enhanced limits. Split the selection into smaller packs."
            )
    if not keys:
        raise ValueError(
            "No changed textures. Choose --all to include every selected key."
        )
    output.parent.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=output.parent) as tmp:
        path = Path(tmp) / output.name
        write_pack(path, entries)
        if path.stat().st_size > MAX_PACK_BYTES:
            raise ValueError("Archive exceeds the Enhanced size limit")
        verify_pack(
            path,
            {
                "textures": keys,
                "bytes": path.stat().st_size,
                "sha256": mix.digest(path),
            },
        )
        mix.link(path, output)
    return keys


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_subparsers(dest="mode", required=True)
    start = modes.add_parser("export", help="Copy selected textures to a fresh folder")
    start.add_argument("folder", type=Path)
    start.add_argument("keys", nargs="*")
    start.add_argument("--root", type=Path, default=studio_root())
    start.add_argument("--edition", choices=EDITIONS, default="revamp")
    start.add_argument(
        "--group",
        action="append",
        default=[],
        help="Whole group such as icons or menus",
    )
    start.add_argument(
        "--icons",
        type=Path,
        help="Prefer straight RGBA masters from an icon_fidelity build",
    )
    finish = modes.add_parser(
        "pack", help="Build one standalone ZIP pack from edited PNGs"
    )
    finish.add_argument("folder", type=Path)
    finish.add_argument("output", type=Path)
    finish.add_argument("--all", action="store_true", help="Include unchanged textures")
    args = parser.parse_args()
    try:
        if args.mode == "export":
            keys = export(
                args.root,
                args.folder,
                args.keys,
                edition=args.edition,
                icons=args.icons,
                groups=args.group,
            )
            print(f"Exported {len(keys)} textures to {args.folder}")
        else:
            keys = pack(args.folder, args.output, include_all=args.all)
            print(f"Verified {len(keys)} textures in {args.output}")
    except (BadZipFile, OSError, KeyError, ValueError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
