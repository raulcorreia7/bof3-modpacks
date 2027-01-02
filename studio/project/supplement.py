"""Reproduce the supplemental USA captures and optionally apply them to Faithful."""

import argparse
import hashlib
import json
import shutil
import tempfile
from bisect import bisect_right
from collections import Counter, defaultdict
from contextlib import ExitStack
from pathlib import Path
from zipfile import ZipFile

from capture_faithful import JOURNEY
from faithful import capture_info, catalog, collect, package
from pack_writer import iter_packs, write_pack
from terrain_faithful import rgba

from .. import extend, paths, sources, styles, textures, verify
from ..artwork import icons, lamps, portraits
from ..rendering import landmarks, routes
from . import base, map_bindings, regroup
from .extra import capture_keys as extra_keys

COUNTS = {
    "wide": 109,
    "steelshore": 4,
    "steelpier": 4,
    "fieldviews": 32,
    "commands": 33,
    "portraits": 8,
    "shopfaces": 11,
    "quantity": 9,
    "landmarks": 966,
}
# Sorted group/key lines from the USA replays. The landmark sweep checks its own keys.
GROUP_DIGEST = "7bafe9aa5643242281294bf35cca0924a687e96c82f8a3c245e92de493d8cc05"

# Pack IDs are also used by maps and offline edits. Keep the USA release's
# part boundaries independent of PNG compression and renderer choice. Each
# number starts a new part at that zero-based position in sorted group keys.
PART_STARTS = {
    "areas-010": (256,),
    "areas-020": (248,),
    "areas-030": (576, 769, 930, 1093),
    "areas-040": (267, 415),
    "areas-050": (289,),
    "areas-060": (238,),
    "areas-090": (155,),
    "areas-100": (431, 589),
    "areas-110": (334,),
    "areas-130": (627,),
    "areas-140": (371, 526),
    "areas-150": (324,),
    "areas-170": (292, 477),
    "battle": (900,),
    "camp": (857,),
    "dauna": (295, 1193, 2003, 2214, 2417),
    "journey": (894, 1792, 2692, 3592),
    "landmarks": (753,),
    "terrain-000": (900, 1800),
    "terrain-010": (900, 1465),
    "terrain-020": (900, 1343),
    "terrain-030": (900, 1800, 1961),
    "terrain-040": (900, 1311),
    "terrain-050": (900, 1311),
    "terrain-070": (900, 1061),
    "terrain-080": (900,),
    "terrain-090": (774,),
    "terrain-100": (900, 1323),
    "terrain-110": (900,),
    "terrain-120": (900, 1246),
    "terrain-140": (900, 1800, 2203, 2360),
    "terrain-150": (900, 1800),
    "terrain-160": (663,),
    "terrain-170": (900, 1800, 2262, 2422),
    "terrain-180": (685, 817),
    "woods": (894, 1757),
}
# The lettering packs arrived in separate batches. Positions refer to the
# sorted 1,168 base glyphs after moving icons. Later quantity marks form part 5.
LETTERING_PARTS = {
    1: {
        *range(3),
        *range(140, 520),
        *range(521, 590),
        635,
        750,
        846,
        912,
        913,
        914,
        917,
        919,
        922,
        924,
        925,
        927,
        932,
        935,
        939,
        941,
        943,
        948,
        952,
        953,
        957,
        961,
        971,
        982,
        995,
        1015,
        1016,
    },
    2: range(1020, 1166),
    3: {*range(3, 140), 520, 681, 788, 849, 1166, 1167},
}
OWNER_DIGEST = "b11a11c89f00eac41671532970c05a7db039834facaf04374de72be3e2bf3cd5"

# Give each inventory tab enough rows to display its labels and quantity marks.
ITEMS = {
    "mod.toml": b"""api_version = 1
api = 1
id = "items"
name = "Battle inventory"
capabilities = ["inventory.write"]
""",
    "scripts/control.luau": b"""after(60510, function()
    for category = 0, 3 do
        for id = 1, 20 do
            game.inventory.set(category, id, 2)
        end
    end
end)
""",
}


def route(name):
    tool = routes._route_tool(paths.enhanced_root())
    return tool["load"](tool["ROUTES_DIR"] / f"{name}.txt")


def inventory_route(script):
    prefix, attack, tail = script.rpartition("press cross every 15 for 3500")
    if not attack or tail.strip():
        raise ValueError("The road battle route has changed")
    tabs = "hold right for 6\nwait vblanks 85\n" * 3
    return (
        prefix
        + "wait vblanks 20\nhold left for 25\nwait vblanks 10\nhold right for 25\n"
        + "wait vblanks 10\nhold l1 for 25\nwait vblanks 10\nhold r1 for 25\n"
        + "wait vblanks 100\nhold down for 5\nhold down cross for 6\nwait vblanks 100\n"
        + tabs
        + "hold triangle for 6\nwait vblanks 110\n"
        + "hold up for 5\nhold up cross for 6\nwait vblanks 100\n"
        + tabs
    )


def journey(root, binary, disc, captures, seen):
    print("Capture 21:9 journey and battle inventory", flush=True)
    script = route(JOURNEY)
    with tempfile.TemporaryDirectory(dir=captures.parent) as temp:
        work = Path(temp)
        mod = work / "items.zip"
        write_pack(mod, ITEMS)
        dumps = base.replay(
            binary,
            disc,
            work,
            inventory_route(script.flat),
            62500,
            set(script.requires),
            settings=("video.aspect=display", "video.widescreen=21_9"),
            mods=(mod,),
        )
        # Keep the decoded command metadata, including which keys matched the replay.
        icons.export(root, work / "commands", dumps=(dumps,))
        base.retain(work / "commands/captures", "commands", captures, seen)
        base.retain(dumps, "wide", captures, seen)
        for group in ("portraits", "shopfaces"):
            portraits.export(root, work / group, shop=group == "shopfaces")
            base.retain(work / group / "candidates", group, captures, seen)


def camp_card(binary, disc, work, camp):
    seed = work / "camp"
    if camp is not None:
        if not (camp / "card1.mcr").is_file():
            raise ValueError("Choose a camp save directory containing card1.mcr")
        seed.mkdir()
        shutil.copyfile(camp / "card1.mcr", seed / "card1.mcr")
        return seed

    print("Create a disposable camp card", flush=True)
    script = route("save-and-load")
    with tempfile.TemporaryDirectory(dir=work) as temp:
        folder = Path(temp)
        base.replay(binary, disc, folder, script.flat, 93000, set(script.requires))
        if not (folder / "saves/card1.mcr").is_file():
            raise RuntimeError("The save route did not create its camp card")
        return (folder / "saves").rename(seed)


def rooms(binary, disc, camp, captures, seen):
    print("Capture alternate field views", flush=True)
    prefix, movement, _ = route("h3-start").flat.partition("hold down left")
    if not movement:
        raise ValueError("Camp route has changed")
    views = json.loads((paths.STUDIO_DIR / "field_views.json").read_bytes())
    singles = views["single_rooms"]
    # The two views of area075 share draws. The shore owns the first occurrence.
    plan = [
        ("steelshore", {"area": 75, "cell": [30, 106]}),
        ("steelpier", singles["shore075"]),
        *(("fieldviews", singles[k]) for k in ("arena080", "forge120", "town007")),
    ]
    for group, room in plan:
        area = room["area"]
        field = {"steps": [[area, *room["cell"]]], "loaded": [area]}
        with tempfile.TemporaryDirectory(dir=captures.parent) as temp:
            dumps = base.replay(
                binary,
                disc,
                Path(temp),
                prefix,
                3400 if area == 75 else 3060,
                {"fast-cd-load"},
                camp=camp,
                field=field,
            )
            base.retain(dumps, group, captures, seen)


def check_groups(captures):
    pairs = sources.discover([captures])
    counts = Counter(path.parent.name for path in pairs.values())
    grouped = [
        f"{path.parent.name}/{key}"
        for key, path in pairs.items()
        if path.parent.name != "landmarks"
    ]
    digest = hashlib.sha256("\n".join(sorted(grouped)).encode()).hexdigest()
    if counts != COUNTS or digest != GROUP_DIGEST:
        raise ValueError(
            "Supplemental render keys differ from the USA capture plan. "
            "Check the unextended Faithful base, disc, camp card and Enhanced routes. "
            f"Expected {COUNTS}, got {dict(counts)}. Group digest {digest}."
        )
    return pairs


def finish(captures):
    pairs = collect((p.name, p) for p in sorted(captures.iterdir()))
    for group, path in pairs.values():
        if path.parent.name == "wide" and group == "lettering":
            target = captures / "quantity"
            target.mkdir(exist_ok=True)
            for file in (path, path.with_suffix(".json")):
                file.rename(target / file.name)
    check_groups(captures)
    return dict(COUNTS)


def work_directory(stack, output):
    output.parent.mkdir(parents=True, exist_ok=True)
    temp = stack.enter_context(tempfile.TemporaryDirectory(dir=output.parent))
    return Path(temp).resolve()


def supplement(
    root: Path,
    output: Path,
    binary: Path,
    disc: Path,
    camp: Path | None = None,
    *,
    extra_directory: Path | None = None,
) -> dict[str, int]:
    for folder in (output, extra_directory):
        if folder is not None and (folder.exists() or folder.is_symlink()):
            raise FileExistsError(folder)
    if extra_directory is not None:
        primary, other = output.resolve(), extra_directory.resolve()
        if primary.is_relative_to(other) or other.is_relative_to(primary):
            raise ValueError("Choose separate directories for captures and extra draws")

    records = root / "originals/textures.json"
    seen = {row["id"] for row in json.loads(records.read_bytes())}
    binary, disc = binary.resolve(), disc.resolve()
    with ExitStack() as stack:
        work = work_directory(stack, output)
        extra = None
        if extra_directory is not None:
            extra = work_directory(stack, extra_directory) / "extra"
        seed = camp_card(binary, disc, work, camp)
        captures = work / "captures"
        captures.mkdir()
        journey(root, binary, disc, captures, seen)
        rooms(binary, disc, seed, captures, seen)
        print("Capture landmark views", flush=True)
        folder = landmarks.capture(
            binary, disc, seed, work / "landmarks", seen, extra_directory=extra
        )
        base.retain(folder, "landmarks", captures, seen)
        counts = finish(captures)
        with ExitStack() as rollback:
            if extra is not None:
                extra.rename(extra_directory)
                rollback.callback(extra_directory.rename, extra)
            captures.rename(output)
            rollback.pop_all()
    return counts


def owner_digest(owners):
    lines = sorted(f"{pack}/{key}" for key, pack in owners.items())
    return hashlib.sha256("\n".join(lines).encode()).hexdigest()


def pack_owners(groups):
    by_group = defaultdict(list)
    for key, group in groups.items():
        by_group[group].append(key)
    owners = {}
    for group, keys in by_group.items():
        starts = PART_STARTS.get(group, ())
        for rank, key in enumerate(sorted(keys)):
            part = 1 + bisect_right(starts, rank)
            if group == "lettering":
                part = next(
                    (p for p, rows in LETTERING_PARTS.items() if rank in rows), 4
                )
            owners[key] = (
                "faithful-lettering-05"
                if group == "quantity"
                else f"faithful-{group}-{part:02}"
            )
    return owners


def release_owners(root, stage, records, additions):
    groups = {
        row["id"]: row["pack"].removeprefix("faithful-").rsplit("-", 1)[0]
        for row in records
    }
    for key, path in additions.items():
        name = path.parent.name
        groups[key] = "portraits" if name == "shopfaces" else name

    commands = stage / "commands"
    icons.export(root, commands)
    keys = regroup.selection([commands / "index.json", commands / "extras.json"])
    groups.update(dict.fromkeys(keys, "icons"))
    faces = portraits.export(root, stage / "portraits")
    groups.update({row["key"]: "portraits" for row in faces})
    lights = lamps.LANTERNS + lamps.CANDLES + lamps.SPARKS
    groups.update(dict.fromkeys(lights, "lighting"))
    owners = pack_owners(groups)
    if (
        len(owners) != len(records) + len(additions)
        or owner_digest(owners) != OWNER_DIGEST
    ):
        raise ValueError(
            "Unexpected USA render keys or pack ownership. Use a complete unextended "
            "Faithful base and its matching supplemental captures."
        )
    return owners


def map_index(root, stage, records, owners):
    """Rebind all areas, including fully transparent terrain cells."""
    catalog_dir = root / "work/t1-extracted/catalog"
    meshes = root / "work/t2-prepared/meshes"
    index = root / "maps/index.json"
    rows = json.loads(index.read_bytes())
    hashes = {(r["width"], r["height"], r["source_sha256"]): r["id"] for r in records}
    bindings = {}
    for name, entries in base.map_uploads(catalog_dir).items():
        sheet, colors = base.map_data(catalog_dir, entries)
        lut = rgba(colors).reshape(-1, 4)
        packs = set()
        for offset, tile, _ in map_bindings._tiles(meshes / f"{name}.glb", sheet):
            height, width = tile.shape
            if (width, height) not in ((16, 16), (64, 32)):
                continue
            pixels = lut[tile.astype("int32") + offset]
            digest = hashlib.sha256(pixels.tobytes()).hexdigest()
            key = hashes.get((width, height, digest))
            if key is None:
                raise ValueError(
                    f"No matching Faithful source for a terrain tile in {name}"
                )
            packs.add(owners[key] + ".zip")
        bindings[name.rsplit("_", 1)[-1]] = sorted(packs)
    if len(rows) != len(bindings) or {row["area"] for row in rows} != bindings.keys():
        raise ValueError("The map index and extracted terrain uploads disagree")
    for row in rows:
        row["packs"] = bindings[row["area"]]
    (stage / "maps").mkdir()
    (stage / "maps/index.json").write_text(json.dumps(rows, separators=(",", ":")))
    return index


def pack_entries(keys, previous, archives):
    entries = {}
    for key in keys:
        archive = archives[previous[key]]
        for layer in ("render", "brightmaps", "coverage"):
            path = f"media/{layer}/{key}.png"
            if layer == "render" or path in archive.NameToInfo:
                entries[path] = archive.read(path)
    return entries


def repack(root, stage, previous, owners):
    packs = root / "editions/faithful/packs"
    target = stage / "editions/faithful/packs"
    target.mkdir(parents=True)
    changed = set()
    members = defaultdict(list)
    for key, label in owners.items():
        members[label].append(key)
        old = previous[key].stem
        if old != label:
            changed.update((old, label))

    # Keep untouched packs and the display profiles byte-for-byte. The input
    # archives remain open for the duration of this pass only.
    updates = []
    for path in iter_packs(packs):
        if path.stem not in changed:
            sources.stage_file(path, target / path.name, copy=False)
        elif path.stem not in members:
            updates.append(path)
    with ExitStack() as stack:
        archives = {
            path: stack.enter_context(ZipFile(path))
            for path in set(previous.values())
            if path.stem in changed
        }
        for label in sorted(changed.intersection(members)):
            entries = pack_entries(members[label], previous, archives)
            package(target, label.removeprefix("faithful-"), entries)
            updates.append(packs / f"{label}.zip")
    catalog(target)
    if {k: p.stem for k, p in textures.index_packs(target).items()} != owners:
        raise ValueError("Staged archives disagree with USA texture ownership")
    for row in json.loads((target / "catalog.json").read_bytes())["packs"]:
        verify.verify_pack(target / row["file"], row)
    return updates + [packs / "catalog.json", packs / "SHA256SUMS.txt"]


def relocate(root, stage, records, incoming, owners):
    moves = []
    combined = []
    new = json.loads((incoming / "originals/textures.json").read_bytes())
    for source, rows in ((root, records), (incoming, new)):
        for row in rows:
            key, old = row["id"], row["pack"]
            label = owners[key]
            combined.append(dict(row, pack=label))
            if old == label:
                continue
            for folder in ("originals", "editions/faithful/upscaled"):
                image = source / folder / old / f"{key}.png"
                dest = root / folder / label / image.name
                if not image.is_file() or image.is_symlink() or dest.exists():
                    raise ValueError(f"Cannot move {image} to {dest}")
                moves.append((image, dest))
    (stage / "originals").mkdir()
    (stage / "originals/textures.json").write_text(json.dumps(combined, indent=1))
    return moves


def apply(root: Path, output: Path) -> int:
    """Apply the nine primary groups before generating any other editions."""
    root = root.resolve()
    additions = check_groups(output)
    metadata = root / "originals/textures.json"
    records = json.loads(metadata.read_bytes())
    previous = textures.index_packs(root / "editions/faithful/packs")
    labels = {key: path.stem for key, path in previous.items()}
    if len(previous) != len(records) or labels != {r["id"]: r["pack"] for r in records}:
        raise ValueError("Originals and installed Faithful archives disagree")
    if owner_digest(labels) == OWNER_DIGEST:
        if not additions.keys() <= labels.keys():
            raise ValueError("Supplemental captures disagree with installed keys")
        for path in additions.values():
            capture_info(path)
        return len(labels)
    if styles.installed(root) != ["faithful"] or previous.keys() & additions.keys():
        raise ValueError("Apply the supplement to an unextended Faithful base")

    with tempfile.TemporaryDirectory(dir=root) as temp:
        stage = Path(temp)
        owners = release_owners(root, stage, records, additions)
        print("Validate original and supplemental captures", flush=True)
        manifest = sources.stage_sources(root, stage, additions, copy=True)
        if sources.load_sources(manifest).keys() != owners.keys():
            raise ValueError("Render sources disagree with USA texture ownership")
        incoming = stage / "incoming"
        incoming.mkdir()
        extend.prepare_captures(incoming, additions, "supplement")
        previous.update(textures.index_packs(incoming / "editions/faithful/packs"))
        updates = repack(root, stage, previous, owners)
        updates.append(map_index(root, stage, records, owners))
        moves = relocate(root, stage, records, incoming, owners)
        with ExitStack() as rollback:
            sources.publish_pairs(root, stage, rollback)
            regroup.publish(
                root, stage, [*updates, metadata, root / "sources.json"], moves
            )
            rollback.pop_all()
    return len(owners)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--binary", type=Path, default=paths.binary())
    parser.add_argument("--disc", type=Path)
    parser.add_argument(
        "--camp", type=Path, help="Reuse a disposable camp save directory"
    )
    parser.add_argument(
        "--extra-directory", type=Path, help="Keep neighboring field draws separately"
    )
    parser.add_argument(
        "--apply",
        action="store_true",
        help="Install into a fresh Faithful base, reusing OUTPUT if already captured",
    )
    args = parser.parse_args()
    if not (args.apply and args.output.is_dir()):
        disc = paths.require_disc(parser, args.disc)
        counts = supplement(
            args.root,
            args.output,
            args.binary,
            disc,
            args.camp,
            extra_directory=args.extra_directory,
        )
        print(sum(counts.values()), "new keys", counts)
    if args.extra_directory is not None:
        extra = extra_keys(args.extra_directory)
        for key in extra:
            capture_info(args.extra_directory / f"{key}.bin")
        print(len(extra), "additional keys in", args.extra_directory)
    if args.apply:
        print(apply(args.root, args.output), "Faithful keys installed")


if __name__ == "__main__":
    main()
