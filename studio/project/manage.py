"""Create, inspect and move independent Studio projects."""

import argparse
import json
import subprocess
import tempfile
from pathlib import Path

from . import config, intake, regroup


def _root(path):
    path = Path(path).expanduser()
    if path.is_symlink() or (path.exists() and not path.is_dir()):
        raise ValueError(f"Choose a local project directory instead of {path}")
    return path.resolve()


def _manifest(root):
    data = config.load(root)
    if data is None:
        raise ValueError(
            "Create a Studio project first or use project adopt for an existing library"
        )
    return data


def write(root, data, *, source=None, tool=None):
    """Publish the manifest and optional input in one recoverable operation."""
    with tempfile.TemporaryDirectory(dir=root) as work:
        stage = Path(work)
        moves = []
        if source is not None:
            if "source" in data:
                raise ValueError(
                    "This project already has a disc. Use a new project for another source."
                )
            for folder in ("input", "disc"):
                dest = root / folder
                if dest.is_symlink() or dest.exists():
                    raise FileExistsError(
                        f"Keep existing {dest} and import into a fresh project"
                    )
            record = intake.install(stage, source, tool=tool)
            data = {**data, "source": record}
            moves = [
                (stage / name, root / name)
                for name in ("input", "disc")
                if (stage / name).is_dir()
            ]
        config.save(stage, data)
        regroup.publish(root, stage, (root / config.FILE,), moves)
    return data


def create(root, *, name=None, source=None, tool=None):
    root = _root(root)
    if root.exists() and any(root.iterdir()):
        raise FileExistsError(
            "Choose a new or empty project folder. Use project adopt for an existing library."
        )
    data = config.initial(name if name is not None else root.name)
    root.mkdir(exist_ok=True, parents=True)
    return write(root, data, source=source, tool=tool)


def adopt(root, name=None):
    """Add an identity to a compatible old library without moving its contents."""
    root = _root(root)
    if config.load(root):
        raise ValueError("This project already has an identity")
    known = (
        "disc/index.json",
        "originals/textures.json",
        "projects/studio/index.sqlite",
        "catalog/inventory.csv",
        "work/t1-extracted/disc_catalog.json",
    )
    if not any(
        (root / p).is_file() and (root / p).resolve() == root / p for p in known
    ):
        raise ValueError("Choose a Studio library or create a fresh project")
    data = config.initial(name if name is not None else root.name)
    if (root / "disc").exists():
        data["source"] = {
            "kind": "tree",
            "path": "disc",
            "files": len(json.loads((root / "disc/index.json").read_bytes())["files"]),
            "sha256": intake.tree_stamp(root / "disc"),
        }
    return write(root, data)


def inspect(root, *, verify=False):
    data = _manifest(root)
    if verify and (record := data.get("source")):
        if intake.tree_stamp(root / "disc") != record["sha256"]:
            raise ValueError("Project source has changed")
        if record["kind"] == "image":
            image = root / record["path"]
            if not image.is_file() or image.resolve() != image:
                raise ValueError("Missing or linked project image")
            if (
                "inputSha256" in record
                and intake.input_stamp(image.parent) != record["inputSha256"]
            ):
                raise ValueError("Project image or track has changed")
    stages = {
        "disc": "disc/index.json",
        "extracted": "work/t1-extracted/disc_catalog.json",
        "prepared": "work/t2-prepared",
        "catalog": "catalog/inventory.csv",
        "textures": "originals/textures.json",
        "animation": "frames/index.json",
        "casts": "draw-stream/index.json",
        "browser": "app/.rune-studio",
    }
    return {
        **data,
        "available": [k for k, path in stages.items() if (root / path).exists()],
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "action", choices=("create", "adopt", "import", "rename", "info", "verify")
    )
    parser.add_argument("root", type=Path)
    parser.add_argument("--name")
    parser.add_argument(
        "--disc", type=Path, help="Local CUE, BIN, ISO or extracted disc folder"
    )
    parser.add_argument("--tool", type=Path, help="Path to the bof3 disc utility")
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args()
    if args.disc and args.action not in ("create", "import"):
        parser.error("--disc needs create or import")
    if args.action == "import" and not args.disc:
        parser.error("Choose the game source with --disc")
    if args.action == "rename" and args.name is None:
        parser.error("Choose a new project name with --name")
    if args.name is not None and args.action not in ("create", "adopt", "rename"):
        parser.error("--name needs create, adopt or rename")
    if args.tool and not args.disc:
        parser.error("--tool needs --disc")
    try:
        root = _root(args.root)
        if args.action == "create":
            create(root, name=args.name, source=args.disc, tool=args.tool)
        elif args.action == "adopt":
            adopt(root, args.name)
        elif args.action == "import":
            write(root, _manifest(root), source=args.disc, tool=args.tool)
        elif args.action == "rename":
            write(root, {**_manifest(root), "name": config.name_for(args.name)})
        if (
            args.action in ("rename", "adopt", "import")
            and (root / "app/.rune-studio").is_file()
        ):
            from .. import app

            app.install(root, catalog_only=True)
        data = inspect(root, verify=args.action == "verify")
    except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as error:
        parser.error(str(error))
    if args.json:
        print(json.dumps(data, ensure_ascii=False))
    else:
        print(f"{data['name']}  ·  {root}")
        print("Available  " + (", ".join(data["available"]) or "Projects and Compare"))
