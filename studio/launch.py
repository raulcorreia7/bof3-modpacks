"""Start the local Enhanced binary with exactly one display profile."""

import argparse
import hashlib
import json
import os
import subprocess
import tempfile
from contextlib import contextmanager
from pathlib import Path
from zipfile import BadZipFile

from pack_writer import is_pack_file, iter_packs, resolve_pack

from . import paths
from .build import PROFILES
from .media import launch_media
from .project import mix
from .rendering.comparison import CONTROLS, settings
from .styles import EDITIONS, edition_root
from .verify import verify_pack

TEXTURE_MAP_LIMIT = 12 * 1024**2
ITEMS = mix.ITEMS
FILTERS = ("nearest", "bilinear", "sharp_bilinear", "pixel_art_aa")
OUTPUTS = (*FILTERS, "bicubic", "lanczos", "cas", "fsr1")


def select(packs, profile, groups, edition="faithful"):
    catalog = json.loads((packs / "catalog.json").read_text())
    ids = []
    matched = set()
    for row in catalog["packs"]:
        path = packs / row["file"]
        name = path.stem.removeprefix(edition + "-")
        if row["textures"]:
            matches = {g for g in groups if name == g or name.startswith(g + "-")}
            if groups and not matches:
                continue
            matched.update(matches)
        elif name != profile:
            continue
        if hashlib.sha256(path.read_bytes()).hexdigest() != row["sha256"]:
            raise ValueError(f"Checksum mismatch for {path}")
        ids.append(path.stem)
    if set(groups) - matched:
        raise ValueError(f"Unknown groups {sorted(set(groups) - matched)}")
    if f"{edition}-{profile}" not in ids or len(ids) < 2:
        raise ValueError("Missing profile or texture packs")
    return ids


def stage_addons(directory, ids, addons):
    # Enhanced's mod catalog limit is independent of streaming media packs.
    if len(ids) + len(addons) > 256:
        raise ValueError("Enhanced supports at most 256 mods per session")
    selected = set(ids)
    for path in addons:
        if path.stem in selected:
            raise ValueError(f"Duplicate selected mod ID: {path.stem}")
        selected.add(path.stem)
        mix.link(path, directory / path.name)


def data_pack(root, source, directory):
    from .project import game_data

    if source.suffix.lower() != ".json" or not source.is_file():
        raise ValueError("Choose a local Game Data JSON file")
    edits = json.loads(source.read_bytes(), object_pairs_hook=game_data.unique)
    packed = game_data.cook(root, edits)
    directory.mkdir()
    path = directory / (edits["id"] + ".zip")
    path.write_bytes(packed)
    return path


@contextmanager
def overlay(packs, ids, replacements, addons):
    """Keep downloads isolated from the verified base set."""
    if not replacements and not addons:
        yield packs
        return
    records = json.loads((packs / "catalog.json").read_text())["packs"]
    owners = {r["file"]: r for r in records if r["textures"]}
    overrides = {}
    for path in replacements:
        if path.name not in owners or path.stem not in ids or path.name in overrides:
            raise ValueError(
                f"Expected a single replacement for a selected archive: {path}"
            )
        verify_pack(
            path,
            {
                **owners[path.name],
                "bytes": path.stat().st_size,
                "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
            },
        )
        overrides[path.name] = path

    with workspace(packs) as work:
        for name in ids:
            file = resolve_pack(packs, name).name
            mix.link(overrides.get(file, packs / file), work / file)
        stage_addons(work, ids, addons)
        yield work


@contextmanager
def workspace(packs):
    """Prefer a same-device cache for hard links, without writing into the installation."""
    cache = Path(os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache")
    try:
        directory = None
        if cache.is_dir() and cache.stat().st_dev == packs.stat().st_dev:
            directory = cache
        temporary = tempfile.TemporaryDirectory(prefix="bof3-play-", dir=directory)
    except OSError:
        temporary = tempfile.TemporaryDirectory(prefix="bof3-play-")
    with temporary as path:
        yield Path(path)


def assignments(values):
    result = {}
    for pair in values:
        key, _, edition = pair.partition("=")
        if not key or edition not in EDITIONS or key in result:
            raise ValueError(f"Expected a unique key=edition, got {pair!r}")
        result[key] = edition
    return result


def texture_map(path):
    """Read a bounded selection without passing local filenames to Enhanced."""
    from .project.game_data import unique

    try:
        if not path.is_file():
            raise ValueError("Choose a local texture map file")
        with path.open("rb") as stream:
            data = stream.read(TEXTURE_MAP_LIMIT + 1)
    except OSError:
        raise ValueError("Cannot read --textures-json file") from None
    if len(data) > TEXTURE_MAP_LIMIT:
        raise ValueError("--textures-json exceeds 12 MiB")
    try:
        mapping = json.loads(data.decode("utf-8"), object_pairs_hook=unique)
    except (UnicodeDecodeError, json.JSONDecodeError, RecursionError):
        raise ValueError("Expected a UTF-8 JSON object for --textures-json") from None
    if not isinstance(mapping, dict) or not all(
        isinstance(v, str) for v in mapping.values()
    ):
        raise ValueError("Expected a JSON object mapping texture keys to edition names")
    return mapping


@contextmanager
def artwork(args, addons):
    """Resolve shared editions and local edits, keeping the legacy standalone packs path."""
    textures = (
        texture_map(args.textures_json)
        if args.textures_json
        else assignments(args.texture)
    )
    if not (args.mix or textures):
        ids = select(args.packs, args.profile, args.group, args.edition)
        with overlay(args.packs, ids, args.override, addons) as directory:
            yield directory, [*ids, *(path.stem for path in addons)]
        return

    packs = args.packs.resolve()
    root = packs.parent.parent.parent
    if packs != edition_root(root, args.edition) / "packs":
        raise ValueError("Mixing requires the editions/<edition>/packs layout")
    recipe = {
        "version": 1,
        "edition": args.edition,
        "profile": args.profile,
        "groups": args.group,
        "mix": assignments(args.mix),
        "textures": textures,
        # Script and item packs come from the selected local add-ons folder.
        "addons": [],
    }
    with workspace(packs) as work:
        overrides = None
        if args.override:
            overrides = work / "edits"
            overrides.mkdir()
            for path in args.override:
                if not is_pack_file(path) or (overrides / path.name).exists():
                    raise ValueError(f"Expected a unique archive override: {path.name}")
                mix.link(path, overrides / path.name)
        directory = work / "mods"
        mix.overlay(root, recipe, directory, overrides)
        ids = sorted(p.stem for p in iter_packs(directory))
        stage_addons(directory, ids, addons)
        yield directory, [*ids, *(path.stem for path in addons)]


def display(args):
    if args.control or args.media_only:
        cmd = settings(args.control or "original", present=False)
        # Presets leave previously saved radiance settings intact.
        if args.control != "lit":
            cmd.extend(["--set", "video.radiance_cascades=off"])
    else:
        # A look preset would reset precise geometry and motion from the selected profile.
        quality = PROFILES[args.profile]
        cmd = [
            "--internal-res",
            "4",
            "--set",
            "video.texture_scale=4x",
            "--set",
            "video.texture_policy=all",
            "--set",
            f"video.radiance_cascades={quality}",
        ]
        if quality != "off":
            cmd.extend(
                ["--set", "video.light_intensity=55", "--set", "video.light_reach=65"]
            )
    if args.wide:
        cmd.extend(
            ["--set", f"video.widescreen={args.wide}", "--set", "video.aspect=display"]
        )
    if args.motion:
        cmd.extend(["--set", f"video.motion_interpolation={args.motion}"])
        if args.motion != "off":
            cmd.extend(["--set", "video.precise_geometry=true"])
    if args.filter:
        cmd.extend(["--set", f"video.tex_3d_filter={args.filter}"])
    if args.output_filter:
        cmd.extend(["--set", f"video.present_shader={args.output_filter}"])
    return cmd


def run(args):
    extra = args.extra[1:] if args.extra[:1] == ["--"] else args.extra
    launch_media.validate(args)
    with tempfile.TemporaryDirectory(prefix="bof3-session-") as work:
        media = launch_media.arguments(args, Path(work))
        tail = [*display(args), *media, *extra, args.disc]
        if media:
            print(
                f"Session media • {media.count('--pack')} stream packs • {'checked asset replacements' if '--asset-pack' in media else 'stock assets'} • opening {args.movie}",
                flush=True,
            )
        if args.control or args.media_only:
            # Windowed Enhanced restores mods.enabled unless a mod directory is explicit.
            isolated = [] if "--headless" in extra else ["--mods-dir", Path(work)]
            print(
                f"{args.control or 'Original graphics'} • no selectable mods",
                flush=True,
            )
            subprocess.run([args.binary, *isolated, *tail], check=True)
            return
        addons = []
        for name in dict.fromkeys(args.addon):
            path = resolve_pack(args.addons_dir, name)
            if name == ITEMS and args.item_edits:
                from .artwork.items import build

                path = build(Path(work) / "items", edits=args.item_edits)
            elif name == ITEMS:
                mix.items_archive(path)
            elif name == launch_media.FAITHFUL_ITEMS:
                launch_media.faithful_items(path)
            addons.append(path)
        if args.game_data:
            addons.append(
                data_pack(args.root, args.game_data, Path(work) / "game-data")
            )
        with artwork(args, addons) as (directory, ids):
            cmd = [args.binary, "--mods-dir", directory]
            for name in ids:
                cmd.extend(["--mod", name])
            count = len(ids) - len(addons) - 1
            print(
                f"{args.edition} • {count} packs verified, profile {args.profile}, motion {args.motion or 'profile default'}",
                flush=True,
            )
            subprocess.run([*cmd, *tail], check=True)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--binary",
        type=Path,
        default=paths.binary(),
    )
    parser.add_argument("--disc", type=Path)
    parser.add_argument(
        "--root", type=Path, help="Studio root containing editions, audio and movies"
    )
    launch_media.options(parser)
    parser.add_argument("--packs", type=Path)
    parser.add_argument("--edition", choices=EDITIONS)
    parser.add_argument(
        "--wide", choices=("off", "auto", "16_10", "16_9", "18_9", "21_9")
    )
    parser.add_argument(
        "--mix", action="append", default=[], metavar="GROUP_OR_PACK=EDITION"
    )
    textures = parser.add_mutually_exclusive_group()
    textures.add_argument(
        "--texture", action="append", default=[], metavar="KEY=EDITION"
    )
    textures.add_argument(
        "--textures-json",
        type=Path,
        metavar="PATH",
        help="UTF-8 JSON object mapping texture keys to editions (up to 12 MiB)",
    )
    parser.add_argument(
        "--control",
        choices=CONTROLS,
        help="Compare unmodified renderer modes without any packs",
    )
    parser.add_argument("--filter", choices=FILTERS)
    parser.add_argument("--output-filter", choices=OUTPUTS)
    parser.add_argument(
        "--item-edits",
        type=Path,
        help="32×32 RGBA overrides in CATEGORY/ID.png for illustrated-items",
    )
    parser.add_argument(
        "--game-data",
        type=Path,
        metavar="EDITS.json",
        help="Validate and cook a temporary Game Data pack for this modded session",
    )
    parser.add_argument("--override", action="append", type=Path, default=[])
    parser.add_argument(
        "--addon",
        action="append",
        default=[],
        choices=[
            ITEMS,
            launch_media.FAITHFUL_ITEMS,
            *sorted(
                path.name
                for path in (paths.MODS_DIR / "packs").glob("*")
                if (path / "mod.toml").is_file()
            ),
        ],
    )
    parser.add_argument("--addons-dir", type=Path)
    parser.add_argument("--group", action="append", default=[])
    parser.add_argument("--profile", choices=PROFILES, default=None)
    parser.add_argument(
        "--motion", choices=("off", "standard", "smooth", "fluid"), default=None
    )
    parser.add_argument("extra", nargs=argparse.REMAINDER)
    args = parser.parse_args(argv)
    if (args.control or args.media_only) and any(
        (
            args.edition,
            args.profile,
            args.packs,
            args.mix,
            args.texture,
            args.textures_json,
            args.group,
            args.addon,
            args.override,
            args.item_edits,
            args.game_data,
        )
    ):
        parser.error(
            "--control and --media-only cannot load profiles, editions or mods"
        )
    if args.item_edits and ITEMS not in args.addon:
        parser.error("--item-edits requires --addon illustrated-items")
    if args.root is None and args.packs:
        root = args.packs.resolve().parent.parent.parent
        if (
            args.packs.resolve()
            == edition_root(root, args.edition or "faithful") / "packs"
        ):
            args.root = root
    args.root = (args.root or paths.studio_root()).resolve()
    try:
        args.disc = paths.disc_for(args.root, args.disc)
    except ValueError as error:
        parser.error(str(error))
    if not args.control and not args.media_only:
        args.edition = args.edition or "faithful"
        args.packs = args.packs or edition_root(args.root, args.edition) / "packs"
        args.addons_dir = args.addons_dir or args.root / "addons"
        args.profile = args.profile or (
            "4x" if args.edition == "faithful" else "balanced"
        )
    try:
        run(args)
    except subprocess.CalledProcessError as error:
        parser.exit(
            error.returncode,
            f"Enhanced exited with status {error.returncode}. Check the engine log.\n",
        )
    except (OSError, ValueError, BadZipFile, KeyError, TypeError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
