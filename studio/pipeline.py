"""Run a repeatable Studio stage or inspect a local project's output counts."""

import argparse
import csv
import hashlib
import json
import shlex
import shutil
import subprocess
import sys
import tempfile
from itertools import groupby
from pathlib import Path

from pack_writer import iter_packs, resolve_pack

from . import paths, pipeline_inputs
from .processing import networks
from .project import indexes
from .rendering.comparison import MODES, edition_for
from .styles import EDITIONS, installed

CATALOG = json.loads((paths.STUDIO_DIR / "stages.json").read_bytes())
STAGES = {row["id"]: row["description"] for row in CATALOG["stages"]}
ASSETS = tuple(CATALOG["assets"])

# Each generator takes a fresh output directory at this argument position.
# Keep the public generator CLIs unchanged when the pipeline replaces a result.
GENERATED = {
    "typeface": 2,
    "font_fidelity": 2,
    "icon_fidelity": 2,
    "portrait_study": 1,
    "lamps": 2,
    "emitters": 2,
    "spell_finish": 2,
    "draw_stream": 2,
    "spells": 3,
    "extra": 2,
    "palettes": 3,
    "brightmaps": 3,
    "materials": 3,
    "surface": 2,
    "workflows": 3,
    "movies": 1,
    "audio_trials": 2,
    "banks": 3,
    "xa": 6,
}
MANIFEST = ".studio-generated.json"


def status(root):
    """Report what was actually indexed. A count is not a verification claim."""

    def read(name, default):
        path = root / name
        return json.loads(path.read_bytes()) if path.is_file() else default

    counts = {}
    inventory = root / "catalog/inventory.csv"
    if inventory.is_file():
        with inventory.open(newline="") as stream:
            rows = csv.reader(stream)
            next(rows, None)
            counts["library_records"] = sum(1 for _ in rows)
    editions = installed(root)
    counts["editions"] = len(editions)
    packs = read("editions/faithful/packs/catalog.json", {}).get("packs", [])
    counts["texture_packs"] = sum(bool(p["textures"]) for p in packs)
    counts["texture_keys"] = sum(len(p["textures"]) for p in packs)
    counts["brightmaps"] = sum(
        1 for _ in (root / "editions/faithful/brightmaps").glob("*.png")
    )
    sheets = read("frames/index.json", [])
    counts["sheets"] = len(sheets)
    counts["animation_steps"] = sum(row["count"] for row in sheets)
    counts["maps"] = len(read("maps/index.json", []))
    for folder in ("materials", "relief"):
        counts[folder] = sum(
            p.is_file() for p in (root / folder).glob("area[0-9][0-9][0-9].glb")
        )
    swatches = indexes.swatches(root) or read("palettes/index.json", {})
    palettes = swatches.get("records", [])
    counts["palettes"] = len(palettes)
    counts["mapped_palettes"] = sum(bool(p["matches"]) for p in palettes)
    tables = read("data/index.json", {}).get("tables", [])
    counts["game_tables"] = len(tables)
    counts["game_records"] = sum(len(t["rows"]) for t in tables)
    counts["editable_values"] = sum(len(t["fields"]) * len(t["rows"]) for t in tables)
    banks = read("dialogue/index.json", {}).get("banks", [])
    counts["dialogue_banks"] = len(banks)
    counts["messages"] = sum(len(b["messages"]) for b in banks)
    counts["editable_messages"] = sum(
        m["editable"] for b in banks for m in b["messages"]
    )
    counts["audio_masters"] = len(
        read("audio/masters/index.json", {}).get("tracks", {})
    )
    counts["listening_samples"] = sum(1 for _ in (root / "listening").glob("*/*.flac"))
    counts["movie_packs"] = len(iter_packs(root / "movies"))
    counts["workflow_methods"] = len(read("workflows/metrics.json", {}))
    counts["xa_packs"] = len(read("audio/packs/xa/index.json", {}).get("packs", []))
    counts["scenes"] = len(read("scenes/index.json", []))
    counts["display_comparisons"] = len(
        read("toggles/index.json", {}).get("records", [])
    )
    casts = read("casts/index.json", {}).get("casts", [])
    counts["direct_casts"] = sum(bool(c.get("proof")) for c in casts)
    counts["paired_clips"] = sum(
        {"original", "revamp"}.issubset(c.get("variants", {})) for c in casts
    )
    draws = read("spells/draws.json", {}).get("counts", {})
    counts["spell_draws"] = draws.get("total", 0)
    counts["casts_with_draws"] = draws.get("matched", 0)
    streams = read("draw-stream/index.json", {}).get("casts", [])
    counts["draw_streams"] = len(streams)
    counts["partial_draw_streams"] = sum(bool(c.get("partial")) for c in streams)
    required = (
        "work/t1-extracted/disc_catalog.json",
        "work/t2-prepared/prepared.json",
        "sources.json",
        "originals/textures.json",
        "frames/index.json",
        "catalog/inventory.csv",
        "data/index.json",
        "dialogue/index.json",
        "editions/faithful/packs/catalog.json",
        "maps/index.json",
        "scenes/index.json",
        indexes.locate(root / "gallery.json").name,
    )
    return {
        "counts": counts,
        "editions": editions,
        "missing": [name for name in required if not (root / name).is_file()],
    }


def supplement_step(root, validation):
    return (
        "supplement",
        root,
        validation / "supplement",
        "--apply",
        "--extra-directory",
        validation / "supplement-extra",
    )


def texture_steps(args, validation):
    root = args.root
    packs = root / "editions/faithful/packs"
    if args.source:
        yield "seed", args.source, root
    elif not (packs / "catalog.json").is_file():
        if (
            not args.project
            and not args.faithful_model
            and (args.build / "base/packs").is_dir()
        ):
            yield "build", args.build, root
            yield (
                "textures",
                "extract",
                packs,
                root / "sources.json",
                root / "originals",
            )
            yield "preview", root
        else:
            yield (
                ("base", root, "--faithful-model")
                if args.faithful_model
                else ("base", root)
            )
            yield supplement_step(root, validation)
    elif not resolve_pack(packs, "faithful-landmarks-02").is_file():
        # A previous invocation may have completed the base before interruption.
        index = json.loads((packs / "catalog.json").read_bytes())
        if sum(len(p["textures"]) for p in index["packs"]) == 48040:
            yield supplement_step(root, validation)

    editions = list(dict.fromkeys(args.edition or EDITIONS))
    for name in editions:
        if name != "faithful" and not (root / "editions" / name).exists():
            yield "revamp", root, name
    if (root / "frames/index.json").exists():
        rendered = [name for name in editions if name != "bicubic"]
        if rendered:
            # Editions share decoded source crops, anchors and edge preparation.
            yield "sprites", root, *rendered, "--workers", args.jobs
            yield "sprites", root, *rendered, "--deduplicate", "--workers", args.jobs


def artwork_steps(root, validation, selected):
    if "lettering" in selected:
        yield "font_fidelity", root, validation / "font-finish"
        yield "typeface", root, validation / "typeface"
    if "icons" in selected:
        yield (
            "icon_fidelity",
            root,
            validation / "icon-fidelity",
            "--refine",
            "--compare",
        )
        yield "icon_fidelity", root, validation / "icon-repaint", "--compare"
    if "portraits" in selected:
        yield "portrait_study", validation / "portraits", "--root", root
    if "lighting" in selected:
        yield "lamps", root, validation / "lamps"
        yield "emitters", root, validation / "emitters"
    if "spells" in selected:
        yield "spell_finish", root, validation / "spell-finish"


def install_steps(root, validation, selected):
    editions = installed(root)
    # Three party-panel digits also occur on the lettering page. Icons take
    # precedence even when --asset icons is specified before --asset lettering.
    for asset, path, names in (
        ("lettering", "font-finish/edits", ("revamp",)),
        ("lettering", "typeface/edits", ("rework",)),
        ("icons", "icon-fidelity/edits", ("revamp",)),
        ("icons", "icon-repaint/edits", ("rework",)),
        ("portraits", "portraits/edits", ("rework",)),
        ("lighting", "lamps", editions),
        ("lighting", "emitters/edits", editions),
        ("spells", "spell-finish/edits", ("revamp",)),
    ):
        targets = [name for name in names if name in editions]
        if asset in selected and targets:
            yield "install", root, validation / path, *targets
    if "icons" in selected:
        yield "effects", root, "--validation", validation, "--art-only"


def engine_build(args):
    return (args.binary or paths.binary()).expanduser().resolve().parent.parent


def draw_stream_inputs(args):
    """Catch missing replay inputs before compiling the temporary GPU observer."""
    engine = engine_build(args)
    evidence = args.build / "validation/direct-casts/casts/evidence"
    index = args.root / "work/spell-draws/index.json"
    required = (
        engine / "build.ninja",
        engine / "compile_commands.json",
        engine / "bin/game.so",
        args.root / "originals/textures.json",
        index,
        evidence / "route.txt",
        evidence / "field-seed/card1.mcr",
        evidence / "field-seed/card2.mcr",
    )
    missing = [str(p) for p in required if not p.is_file()]
    if args.disc:
        disc = args.disc / "SLUS_004.22" if args.disc.is_dir() else args.disc
        if not disc.is_file():
            missing.append(str(disc))
    else:
        missing.append(args.disc_error)
    missing.extend(tool for tool in ("ninja", "flac") if not shutil.which(tool))
    if missing:
        raise FileNotFoundError(
            "Run pipeline spells first and check the Enhanced build and tools. "
            "Missing " + ", ".join(missing)
        )

    from .rendering import clips

    rows = json.loads(index.read_bytes())["casts"]
    casts = {row["id"]: row for row in rows}
    if (
        len(rows) != len(casts)
        or casts.keys() != set(map(int, clips.FINISHED))
        or not all(row.get("proof") for row in rows)
    ):
        raise ValueError(f"Expected all {len(clips.FINISHED)} direct casts in {index}")
    for row in rows:
        archive = args.root / "work/t1-extracted/disc" / row["archive"]
        if not archive.is_file():
            raise FileNotFoundError(f"Missing cast {row['id']} archive {archive}")
    return casts


def validate_draw_stream(folder, casts):
    """Check each staged timeline against the installed direct replay evidence."""
    index = json.loads((folder / "index.json").read_bytes())
    if index["version"] != 1 or [c["id"] for c in index["casts"]] != sorted(casts):
        raise ValueError(f"Expected {len(casts)} ordered casts in {folder}")
    for row in index["casts"]:
        validate_stream_cast(folder, row, casts[row["id"]])


def validate_stream_cast(folder, row, cast):
    from .rendering import clips

    num = cast["id"]
    ticks = clips.window(cast)
    path = folder / f"{num:03}.json"
    data = json.loads(path.read_bytes())
    frames = data["frames"]
    if (
        row["path"] != path.name
        or row["keys"] != sorted(cast["draws"])
        or row["frames"] != len(frames)
        or row["draws"] != sum(map(len, frames))
        or row["partial"] != bool(data["omittedTriangles"])
        or row["partial"] != data["partial"]
        or row["omittedTriangles"] != data["omittedTriangles"]
    ):
        raise ValueError(f"Inconsistent draw index for cast {num}")

    effect = [
        i
        for i, frame in enumerate(frames)
        if any(draw["layer"] == "effect" for draw in frame)
    ]
    offset = cast["loaded"] - ticks.start
    phases = {
        "load": offset // ticks.step,
        "firstDraw": min(effect, default=None),
        "lastDraw": max(effect, default=None),
        "finish": (offset + clips.FINISHED[str(num)]) // ticks.step,
    }
    identity = ("id", "proof", "loaded", "archive", "archiveSha256")
    if (
        data["version"] != 1
        or any(data[k] != cast[k] for k in identity)
        or len(frames) != len(ticks)
        or data["firstTick"] != ticks.start
        or data["stride"] != ticks.step
        or data["poster"] != ticks.index(cast["tick"])
        or data["phases"] != phases
    ):
        raise ValueError(f"Draw stream does not match replay for cast {num}")

    audio = path.with_suffix(".flac")
    with audio.open("rb") as stream:
        if (
            data.get("audio") != f"draw-stream/{audio.name}"
            or stream.read(4) != b"fLaC"
        ):
            raise ValueError(f"Invalid draw audio for cast {num}")


def plan(args):
    """Use the same stage entry points from a shell, a desktop action or a dry run."""
    root, build = args.root, args.build
    validation = build / "validation"
    captures = validation / "direct-casts"
    t1 = root / "work/t1-extracted"
    t2 = root / "work/t2-prepared"
    jobs = ("--jobs", args.jobs)
    stage = args.stage
    has_disc = args.project and args.project.get("source")
    if stage == "extract":
        options = ("--bof3-bin", args.tool) if args.tool else ()
        if args.ffi:
            options += ("--bof3-ffi", args.ffi)
        for task in ("extract", "prepare"):
            yield (
                "prepare",
                "--root",
                root,
                task,
                "-i",
                args.disc or "<disc>",
                *jobs,
                *options,
            )
    elif stage == "disc":
        if not has_disc:
            yield "disc", root
    elif stage == "catalog":
        if not has_disc:
            yield "disc", root
        if not (root / "frames/index.json").exists():
            yield "frames", t2, root / "frames"
        if not (root / "enemies.json").exists():
            enemies = validation / "enemies"
            if not (enemies / "enemy-sources.json").exists():
                yield "enemies", t1, enemies
            yield "import_sheets", enemies, root
        elif not (root / "characters.json").is_file():
            yield "characters", root, root / "characters.json"
        yield "inventory", root
        yield "game_data", "index", root, root / "data"
        if paths.bof3_tool(args.tool):
            yield "dialogue", "refresh", root
        else:
            print(
                "Dialogue skipped. Set BOF3_TOOL to the bof3 assets CLI.",
                file=sys.stderr,
            )
        yield "audio", root, "--index-only"
        yield "music", root, root / "music", "--index-only"
        yield "spells", root, t2 / "data/tables/abilities.json", validation / "spells"
        if not (root / "items/index.json").exists():
            yield "items", root / "items", "--tables", t2 / "data/tables"
    elif stage == "textures":
        steps = tuple(texture_steps(args, validation))
        if not steps:
            return
        yield from steps
    elif stage == "supplement":
        yield supplement_step(root, validation)
    elif stage == "extra":
        options = [
            v for e in dict.fromkeys(args.edition or ()) for v in ("--edition", e)
        ]
        yield "extra", validation / "supplement-extra", build / "extra", *options
    elif stage == "actors":
        packs = root / "editions/faithful/packs"
        if all(
            resolve_pack(packs, f"faithful-{group}-01").is_file()
            for group in CATALOG["actorPacks"]
        ):
            return
        sources = validation / "character-packs/sources"
        scratch = validation / "character-stage"
        options = ("--root", root, "--sources", sources, "--stage", scratch)
        if not (sources / "index.json").exists():
            yield "character_sources", root, sources
        if not (scratch / "plan.json").exists():
            yield "character_stage", "prepare", *options
        for name in installed(root):
            yield "character_stage", "render", "--edition", name, *options, *jobs
        # Publication validates every source and edition before cloning the data.
        yield "character_stage", "publish", *options
    elif stage in ("artwork", "apply"):
        requested = getattr(args, "asset", None)
        selected = set(requested or ASSETS)
        if not requested and "rework" not in installed(root):
            selected.discard("portraits")
        if (
            not requested
            and not resolve_pack(
                root / "editions/faithful/packs", "faithful-spells-01"
            ).is_file()
        ):
            selected.discard("spells")
        steps = artwork_steps if stage == "artwork" else install_steps
        yield from steps(root, validation, selected)
    elif stage == "audio":
        library = root / "audio/masters"
        yield "mastering", root, *jobs
        yield "audio", root
        yield (
            "xa",
            "--work",
            root / "work",
            "--mastered",
            library,
            "--out",
            root / "audio/packs/xa",
        )
        yield "banks", root, library, root / "audio/packs/banks", "--granular", *jobs
    elif stage == "listening":
        options = ()
        if args.audio_models:
            options += ("--models", args.audio_models.expanduser().resolve())
        if args.audio_vae:
            checkout, _ = networks.model_paths(args.comfy)
            options += (
                "--comfy",
                checkout.parent,
                "--checkpoint",
                args.audio_vae.expanduser().resolve(),
            )
        yield (
            "audio_trials",
            "--out",
            root / "listening",
            "--root",
            root,
            "--listening",
            *options,
        )
    elif stage == "movies":
        options = ("--anime",) if args.anime else ()
        yield "movies", root / "movies", "--root", root, *options
    elif stage == "workflows":
        checkout, weights = networks.model_paths(args.comfy, args.models)
        yield (
            "workflows",
            root,
            "--output",
            root / "workflows",
            "--comfy",
            checkout,
            "--models",
            weights,
        )
    elif stage == "compare":
        options = ("--root", root, "--validation", validation)
        editions = installed(root)
        modes = [m for m in MODES if not edition_for(m) or edition_for(m) in editions]
        if len(modes) != len(MODES):
            options += ("--modes", *modes)
        yield "fields", *options
        item_pack = resolve_pack(root / "addons", "faithful-items")
        items = ("--items",) if "revamp" in editions and item_pack.is_file() else ()
        yield "story", *options, *items, "--workers", min(args.jobs, 2)
        yield "widescreen", "--validation", validation
        if "revamp" not in editions:
            return
        yield (
            "toggles",
            "--validation",
            validation,
            "--publish",
            root,
            "--packs",
            root / "editions/revamp/packs",
            "--jobs",
            min(3, args.jobs),
        )
    elif stage == "spells":
        draws = captures / "draws"
        if (validation / "spells/index.json").is_file() and not any(
            (validation / name / "seed/saves/card1.mcr").is_file()
            for name in ("field4x", "field-matrix")
        ):
            # The direct-cast fixture needs a camp card even if the full field
            # comparison stage has not been run yet.
            yield (
                "fields",
                "--root",
                root,
                "--validation",
                validation,
                "--only",
                "town007",
                "--modes",
                "plain",
            )
        yield (
            "casts",
            "--direct",
            "--validation",
            validation,
            "--jobs",
            min(args.jobs, 2),
        )
        if not (draws / "index.json").is_file():
            yield (
                "spell_draws",
                root,
                draws,
                "--validation",
                captures,
                "--jobs",
                min(args.jobs, 2),
            )
        if not resolve_pack(
            root / "editions/faithful/packs", "faithful-spells-01"
        ).is_file():
            yield "extend", root, draws / "spells", "spells"
        yield "spell_finish", root, validation / "spell-finish"
        yield "install", root, validation / "spell-finish/edits", "revamp"
        yield "clips", "--root", root, "--validation", captures, *jobs
        yield "cast_media", "--validation", captures, *jobs
        # effects verifies and installs the private spell_draws evidence, even
        # when this workspace already owns all of the spell render keys.
        yield "effects", root, "--validation", validation, "--recordings", captures
    elif stage == "draw_stream":
        yield (
            "draw_stream",
            root,
            root / "draw-stream",
            "--casts",
            captures / "casts",
            "--build",
            engine_build(args),
            *jobs,
        )
    elif stage == "refresh":
        if any(
            (validation / "story-matrix" / name).is_file()
            for name in ("index.json", "selection.json")
        ):
            yield "scenes", root, build
        managed = generated_index(root)
        if not (root / "palettes").exists() or "palettes" in managed:
            yield "palettes", "export", root, root / "palettes"
        if not (root / "brightmaps").exists() or "brightmaps" in managed:
            yield "brightmaps", root, "--output", root / "brightmaps"
        if (root / "maps").is_dir():
            materials = root / "materials"
            if not materials.exists() or "materials" in managed:
                yield "materials", root, "--output", materials
            if not (root / "relief").exists() or "relief" in managed:
                yield (
                    "surface",
                    root,
                    root / "relief",
                    "--all",
                    "--materials",
                    materials,
                    *jobs,
                )
        if (root / "originals/textures.json").is_file():
            yield "bindings", root, "--validation", validation
            yield "duplicates", root
        yield "gallery", root, root if args.project else build / "base"
    elif stage == "verify":
        yield (
            "verify",
            root,
            "--pixels",
            *jobs,
            *(("--complete",) if args.complete else ()),
        )
    if stage in ("catalog", "textures", "actors", "spells", "audio", "compare"):
        yield "navigation", root
    if stage != "verify" and (root / "app/.rune-studio").is_file():
        yield "app", "--catalog-only", "--root", root


def generated_index(parent):
    manifest = parent / MANIFEST
    if manifest.is_symlink() or parent.resolve() != parent.absolute():
        raise ValueError(f"Expected a local pipeline directory at {parent}")
    if not manifest.exists():
        return {}
    data = json.loads(manifest.read_bytes())
    if not isinstance(data, dict) or not all(isinstance(v, str) for v in data.values()):
        raise ValueError(f"Invalid generated file index in {manifest}")
    return data


def fingerprint(folder):
    """Include added files and empty directories so reruns cannot discard edits."""
    if folder.is_symlink() or not folder.is_dir():
        raise ValueError(f"Expected generated files in {folder}")
    digest = hashlib.sha256()
    files = 0
    for path in sorted(folder.rglob("*")):
        if path.is_symlink() or not (path.is_dir() or path.is_file()):
            raise ValueError(f"Unexpected entry in generated output {path}")
        digest.update(path.relative_to(folder).as_posix().encode() + b"\0")
        if path.is_file():
            with path.open("rb") as stream:
                digest.update(b"f" + hashlib.file_digest(stream, "sha256").digest())
            files += 1
        else:
            digest.update(b"d")
    if not files:
        raise ValueError(f"No files generated in {folder}")
    return digest.hexdigest()


def generated_parent(step):
    position = GENERATED.get(step[0])
    return step[position].parent if position is not None else None


def generate(parent, steps, run):
    """Commit a related set of freshly generated folders together."""
    from .project.regroup import publish

    targets = [step[GENERATED[step[0]]] for step in steps]
    original = generated_index(parent)

    def unchanged():
        if generated_index(parent) != original:
            raise ValueError(f"Another pipeline changed {parent}")
        for folder in targets:
            if not folder.exists() and not folder.is_symlink():
                continue
            known = original.get(folder.name)
            if not known or fingerprint(folder) != known:
                raise FileExistsError(
                    f"Preserving edited or unmanaged output {folder}. "
                    "Use a fresh build directory or move the existing files aside."
                )

    unchanged()
    parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=parent) as temp:
        stage = Path(temp)
        updated = original.copy()
        ready = {}
        for step, folder in zip(steps, targets, strict=True):
            position = GENERATED[step[0]]
            target = stage / folder.name
            # Downstream steps in this batch must see the new version before publication.
            run(
                tuple(
                    target if i == position else ready.get(arg, arg)
                    for i, arg in enumerate(step)
                )
            )
            updated[folder.name] = fingerprint(target)
            ready[folder] = target
        (stage / MANIFEST).write_text(json.dumps(updated, sort_keys=True) + "\n")
        unchanged()
        publish(parent, stage, [*targets, parent / MANIFEST], ())
    for folder in targets:
        print("Generated", folder, flush=True)


def install_lettering(step, run):
    """Keep the icon treatment on panel digits in a lettering-only update."""
    from .artwork.panels import PANELS

    with tempfile.TemporaryDirectory(dir=step[2].parent.parent) as temp:
        edits = Path(temp) / "edits"
        ignore = shutil.ignore_patterns(*(f"{k}.png" for k in PANELS))
        shutil.copytree(step[2], edits, ignore=ignore)
        run((*step[:2], edits, *step[3:]))


def execute(args, env):
    steps = tuple(plan(args))
    missing = pipeline_inputs.check(args, steps, env)
    if missing:
        message = f"Missing inputs for {args.stage}\n  " + "\n  ".join(missing)
        if args.dry_run:
            print(message, file=sys.stderr)
        elif args.project or (args.stage == "extract" and not args.disc):
            raise FileNotFoundError(message)
    if args.stage == "draw_stream":
        try:
            casts = draw_stream_inputs(args)
        except (FileNotFoundError, ValueError) as error:
            if not args.dry_run:
                raise
            print(error, file=sys.stderr)
    if any(
        isinstance(v, Path) and v.is_relative_to(args.build)
        for step in steps
        for v in step
    ):
        pipeline_inputs.check_build(args.build, args.project, create=not args.dry_run)

    def run(step):
        python = sys.executable
        if step[0] in (
            "revamp",
            "extend",
            "character_stage",
            "sprites",
            "extra",
            "workflows",
        ) or (
            step[0] in ("base", "movies", "portrait_study")
            and pipeline_inputs.model_files(args, (step,))
        ):
            python = env.get("COMFY_PYTHON", python)
        command = [python, "-m", "studio", *map(str, step)]
        print(shlex.join(command), flush=True)
        if not args.dry_run:
            subprocess.run(command, cwd=paths.MODS_DIR, env=env, check=True)
            if step[0] == "draw_stream":
                validate_draw_stream(step[2], casts)

    lettering_only = (
        args.asset and "lettering" in args.asset and "icons" not in args.asset
    )
    for parent, group in groupby(steps, generated_parent):
        if parent is not None and not args.dry_run:
            generate(parent, list(group), run)
            continue
        for step in group:
            if (
                not args.dry_run
                and lettering_only
                and step[0] == "install"
                and step[2].parent.name == "font-finish"
            ):
                install_lettering(step, run)
            else:
                run(step)


def main():
    parser = argparse.ArgumentParser(
        description=__doc__,
        formatter_class=argparse.RawTextHelpFormatter,
        epilog="\n".join(
            f"{key:12} {description}" for key, description in STAGES.items()
        ),
    )
    parser.add_argument(
        "stage", choices=STAGES, metavar="STAGE", nargs="?", default="status"
    )
    parser.add_argument("--root", type=Path, default=paths.studio_root())
    parser.add_argument(
        "--build", type=Path, help="Override the project's private build directory"
    )
    parser.add_argument("--disc", type=Path)
    parser.add_argument("--binary", type=Path)
    parser.add_argument("--enhanced-root", type=Path, help="Enhanced source checkout")
    parser.add_argument("--extractor", help="Offline remaster executable")
    parser.add_argument("--tool", help="bof3 assets executable")
    parser.add_argument("--ffi", type=Path, help="bof3 shared library for extraction")
    parser.add_argument("--comfy", type=Path, help="ComfyUI checkout")
    parser.add_argument(
        "--faithful-model",
        action="store_true",
        help="Use Anime 6B world detail for a new Faithful base",
    )
    parser.add_argument("--models", type=Path, help="Upscaler model directory")
    parser.add_argument("--comfy-python", help="Python with ComfyUI dependencies")
    parser.add_argument(
        "--source", type=Path, help="Installed Faithful release for the textures stage"
    )
    parser.add_argument(
        "--edition",
        action="append",
        choices=EDITIONS,
        help="Limit textures or extra editions",
    )
    parser.add_argument(
        "--asset",
        action="append",
        choices=ASSETS,
        help="Limit artwork or apply to selected assets. Repeat to combine groups.",
    )
    parser.add_argument(
        "--anime",
        action="store_true",
        help="Also restore the opening with RealESRGAN Anime 6B",
    )
    parser.add_argument(
        "--audio-models",
        type=Path,
        help="Local RNNoise and optional FlashSR directory for listening",
    )
    parser.add_argument(
        "--audio-vae",
        type=Path,
        help="Pinned Stable Audio 3 Small SFX checkpoint for listening",
    )
    parser.add_argument("--jobs", type=int, default=3, choices=range(1, 7))
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="Print individual commands without running them",
    )
    parser.add_argument("--json", action="store_true", help="Machine-readable status")
    parser.add_argument(
        "--complete", action="store_true", help="Require every edition in verify"
    )
    args = parser.parse_args()
    if args.asset and args.stage not in ("artwork", "apply"):
        parser.error("--asset only applies to artwork and apply")
    if args.edition and args.stage not in ("textures", "extra"):
        parser.error("--edition only applies to textures and extra")
    if args.source and args.stage != "textures":
        parser.error("--source only applies to textures")
    if args.faithful_model:
        if args.stage != "textures" or args.source:
            parser.error("--faithful-model requires textures without --source")
        if (args.root.expanduser() / "editions/faithful/packs/catalog.json").exists():
            parser.error(
                "--faithful-model requires a fresh project without a Faithful base"
            )
    if args.complete and args.stage != "verify":
        parser.error("--complete only applies to verify")
    if args.anime and args.stage != "movies":
        parser.error("--anime only applies to movies")
    if (args.audio_models or args.audio_vae) and args.stage != "listening":
        parser.error("--audio-models and --audio-vae only apply to listening")
    if args.json and args.stage != "status":
        parser.error("--json only applies to status")
    args.root = args.root.expanduser().resolve()
    if args.stage == "status":
        report = status(args.root)
        if args.json:
            print(json.dumps(report, indent=2))
        else:
            print(args.root)
            for name, value in report["counts"].items():
                print(f"{value:9,}  {name.replace('_', ' ')}")
            if report["missing"]:
                print("Missing", ", ".join(report["missing"]))
        return
    try:
        env = pipeline_inputs.configure(args)
    except ValueError as error:
        parser.error(str(error))
    execute(args, env)


if __name__ == "__main__":
    main()
