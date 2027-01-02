"""Resolve the inputs for the selected pipeline commands before creating outputs."""

import os
import shutil

from pack_writer import resolve_pack

from . import paths, prepare
from .processing import networks
from .project import config, indexes
from .styles import EDITIONS, installed, pack_path

OWNER = ".studio-project"


def command_path(value):
    """Keep PATH commands portable and preserve virtual environment symlinks."""
    if not value:
        return None
    value = os.path.expanduser(value)
    return os.path.abspath(value) if os.path.dirname(value) else value


def configure(args):
    root = args.root
    args.project = config.load(root)
    default = paths.build_root(root)
    args.build = (args.build or default).expanduser().resolve()
    managed = args.project and args.build == default
    if root.is_relative_to(args.build) or (
        args.build.is_relative_to(root) and not managed
    ):
        raise ValueError("Choose separate build and project directories")
    if args.stage not in ("extract", "disc", "audio", "verify"):
        check_build(args.build, args.project)

    env = {**os.environ, "BOF3_MODPACKS_ROOT": str(root)}
    for key, value in (
        ("BOF3_TOOL", args.tool),
        ("REMASTER_CLI", args.extractor),
        ("COMFY_PYTHON", args.comfy_python),
    ):
        if command := command_path(value or env.get(key)):
            env[key] = command
    if args.project:
        env["BOF3_ROUTE_DIR"] = str(args.build / "routes")
        if args.project.get("source"):
            env["BOF3_TREE"] = str(root / "disc")
    args.tool = env.get("BOF3_TOOL")
    if args.ffi:
        args.ffi = args.ffi.expanduser().resolve()
    if args.enhanced_root:
        checkout = args.enhanced_root.expanduser().resolve()
        env["BOF3_ENHANCED_ROOT"] = str(checkout)
        if not args.binary and not env.get("BOF3_BINARY"):
            args.binary = checkout / "build/linux-x64/bin/bof3-enhanced"
    if args.binary:
        args.binary = args.binary.expanduser().resolve()
        env["BOF3_BINARY"] = str(args.binary)
    if args.source:
        args.source = args.source.expanduser().resolve()
    if args.disc or args.stage in (
        "extract",
        "textures",
        "supplement",
        "spells",
        "draw_stream",
        "compare",
    ):
        try:
            args.disc = paths.disc_for(root, args.disc).resolve()
        except ValueError as error:
            args.disc_error = str(error)
        else:
            env["BOF3_DISC"] = str(args.disc)
    return env


def check_build(build, project, *, create=False):
    """An existing build with unknown ownership may contain another game's captures."""
    if not project:
        return
    owner = build / OWNER
    if owner.is_symlink() or (owner.exists() and not owner.is_file()):
        raise ValueError(f"Invalid build owner in {build}")
    if owner.is_file():
        if owner.read_text().strip() != project["id"]:
            raise ValueError(
                f"Build belongs to a different project. Choose another --build for {build}"
            )
        return
    if build.exists() and (not build.is_dir() or any(build.iterdir())):
        raise ValueError(
            f"Unknown build owner. Choose an empty --build instead of {build}"
        )
    if create:
        build.mkdir(parents=True, exist_ok=True)
        with owner.open("x") as stream:
            stream.write(project["id"] + "\n")


def model_files(args, steps):
    editions = set()
    for step in steps:
        if step[0] == "sprites" and "--deduplicate" not in step:
            editions.update(step[2 : step.index("--workers")])
        elif step[0] == "revamp":
            editions.add(step[2])
        elif step[:2] == ("character_stage", "render"):
            editions.add(step[step.index("--edition") + 1])
        elif step[0] == "portrait_study":
            editions.update(
                name
                for name in ("ultralite", "anime")
                if not pack_path(args.root, name, "portraits").is_file()
            )
        elif (
            step[0] == "base"
            and "--faithful-model" in step
            or step[0] == "movies"
            and "--anime" in step
        ):
            editions.add("anime")
        elif step[0] == "extra":
            editions.update(args.edition or ())
        elif step[0] == "extend":
            editions.update(installed(args.root))
    if "rework" in editions:
        editions.update(("anime", "ultralite"))
    return [file for name, file in networks.MODELS.items() if name in editions]


def project_files(args, steps, commands):
    root = args.root
    validation = args.build / "validation"
    t1 = root / "work/t1-extracted"
    t2 = root / "work/t2-prepared"
    faithful = root / "editions/faithful/packs"
    if "seed" in commands:
        yield args.source / "sources.json"
        yield args.source / "editions/faithful/packs/catalog.json"
        yield args.source / "editions/faithful/packs/SHA256SUMS.txt"
    if "disc" in commands:
        yield t1 / "disc/SLUS_004.22"
    if "base" in commands:
        yield t2 / "meshes"
    if "supplement" in commands and not (validation / "supplement").is_dir():
        yield t2 / "prepared.json"
    if commands.intersection(("inventory", "gallery")):
        yield t1 / "disc_catalog.json"
    if commands.intersection(("inventory", "base", "palettes", "character_sources")):
        yield t1 / "catalog/assets.jsonl"
    if commands.intersection(
        (
            "inventory",
            "gallery",
            "mastering",
            "verify",
            "sprites",
            "character_sources",
        )
    ):
        yield t2 / "prepared.json"
    if "inventory" in commands:
        yield t2 / "audio/catalog.json"
        yield t2 / "audio/music/index.json"
        for table in (
            "abilities",
            "weapons",
            "armor",
            "items",
            "accessories",
            "shops",
            "level-growth",
        ):
            yield t2 / f"data/tables/{table}.json"
        if "items" in commands:
            yield t2 / "data/tables/vital-items.json"
    if commands.intersection(("gallery", "verify", "character_sources")):
        yield root / "frames/index.json"
    if "character_sources" in commands:
        yield root / "characters.json"
    if "extra" in commands:
        yield validation / "supplement-extra"
    if "typeface" in commands:
        yield t2 / "ui/fonts"
    if commands.intersection(("icon_fidelity", "effects")):
        yield t1 / "catalog/code/BIN/ETC/GAME/0.emi0"
        yield t1 / "catalog/palette/BIN/ETC/FIRST/8.clut"
        yield t1 / "catalog/texture/BIN/ETC/FIRST/3.img"
    if "portrait_study" in commands:
        yield pack_path(root, "faithful", "portraits")
        yield pack_path(root, "rework", "portraits")
        yield root / "originals/faithful-portraits-01"
    if "effects" in commands:
        yield validation / "spells/index.json"
        yield root / "items/index.json"
    if "casts" in commands:
        yield t1 / "disc/BIN/BMAGIC"
        yield root / "editions/revamp/packs/catalog.json"
    if "brightmaps" in commands:
        yield resolve_pack(faithful, "faithful-balanced")
    if "spell_finish" in commands and "extend" not in commands:
        from .rendering.spell_finish import INFERNO

        if not any((root / "originals").glob(f"faithful-spells-*/{INFERNO}.png")):
            yield root / f"originals/faithful-spells-*/{INFERNO}.png"
    if "workflows" in commands:
        yield root / "originals/textures.json"
    if "movies" in commands:
        from .media.movies import MASTER

        yield root / MASTER
        yield root / "catalog/capcom30.webm"
    if "audio_trials" in commands:
        yield indexes.locate(root / "audio/tracks.json")
        yield root / "audio/masters/index.json"
        if args.audio_models:
            folder = args.audio_models.expanduser()
            yield folder / "lq.rnnn"
            yield folder / "mp.rnnn"
        if args.audio_vae:
            checkout, _ = networks.model_paths(args.comfy)
            yield checkout.parent / ".venv/bin/python"
            yield checkout.parent / "ComfyUI/comfy/ldm/audio/vae_sa3.py"
            yield args.audio_vae.expanduser()
    if "banks" in commands:
        yield t2 / "audio/banks"
        yield t1 / "disc"
    if args.complete:
        for edition in EDITIONS:
            yield root / f"editions/{edition}/packs/catalog.json"
    if args.stage == "apply":
        for step in steps:
            if step[0] == "install":
                yield step[2]
    if commands.intersection(("seed", "base", "build")) or not commands:
        return
    if commands.intersection(
        ("character_stage", "revamp", "supplement", "verify", "gallery", "extend")
    ):
        yield faithful / "catalog.json"
        yield root / "originals/textures.json"
    if commands.intersection(("extend", "character_stage", "supplement")):
        yield root / "sources.json"
    if commands.intersection(
        ("lamps", "icon_fidelity", "typeface", "install", "spell_draws")
    ):
        yield root / "originals/textures.json"


def verify_source(args, needs_disc):
    source = args.project and args.project.get("source")
    if not source:
        return
    from .project.intake import input_stamp, tree_stamp

    if (
        source.get("inputSha256")
        and (
            args.stage == "disc"
            or (needs_disc and args.disc == args.root / source["path"])
        )
        and input_stamp(args.root / "input") != source["inputSha256"]
    ):
        raise ValueError(
            "The project's local image or tracks differ from the imported source"
        )
    if args.stage not in ("disc", "catalog") and not (
        needs_disc and args.disc == args.root / "disc"
    ):
        return
    if tree_stamp(args.root / "disc") != source["sha256"]:
        raise ValueError("The project's disc files differ from the imported source")
    if args.stage == "disc":
        print("Verified", args.root / "disc")


def check(args, steps, env):
    commands = {step[0] for step in steps}
    capture = bool(commands.intersection(("base", "fields", "casts", "story")))
    if "supplement" in commands and not (args.build / "validation/supplement").is_dir():
        capture = True
    verify_source(args, capture or "prepare" in commands or "draw_stream" in commands)
    required = list(project_files(args, steps, commands))
    missing = []
    if capture or "prepare" in commands:
        if args.disc is None:
            missing.append(args.disc_error)
        else:
            required.append(
                args.disc / "SLUS_004.22" if args.disc.is_dir() else args.disc
            )
    if capture:
        required.append(
            (args.enhanced_root or paths.enhanced_root()).expanduser()
            / "tools/route.py"
        )
        binary = args.binary or paths.binary()
        if not binary.is_file() or not os.access(binary, os.X_OK):
            missing.append(str(binary))
        if "casts" in commands:
            required.append(binary.with_name("game.so"))
    if "prepare" in commands and not prepare.executable(env.get("REMASTER_CLI")):
        missing.append("remaster (--extractor or REMASTER_CLI)")
    if "prepare" in commands and args.ffi:
        required.append(args.ffi)
    if (
        "banks" in commands or ("prepare" in commands and args.tool)
    ) and not paths.bof3_tool(args.tool):
        missing.append("bof3 (--tool or BOF3_TOOL)")
    if commands.intersection(
        ("mastering", "clips", "movies", "audio_trials")
    ) and not shutil.which("ffmpeg"):
        missing.append("ffmpeg")
    if commands.intersection(("clips", "movies")) and not shutil.which("ffprobe"):
        missing.append("ffprobe")
    if commands.intersection(("items", "portrait_study")) and not shutil.which(
        "rsvg-convert"
    ):
        missing.append("rsvg-convert")
    models = model_files(args, steps)
    if models or "workflows" in commands:
        checkout, weights = networks.model_paths(args.comfy, args.models)
        env.update(COMFYUI=str(checkout), UPSCALE_MODELS=str(weights))
        interpreter = env.setdefault("COMFY_PYTHON", networks.model_python(checkout))
        if not shutil.which(interpreter):
            missing.append(f"ComfyUI Python {interpreter}")
        required.append(checkout / "folder_paths.py")
        required.extend(weights / name for name in models)
    missing.extend(str(path) for path in required if not path.exists())
    return list(dict.fromkeys(missing))
