"""Manage local, reversible asset revisions and export editable or playable ZIPs."""

import argparse
import json
import sqlite3
import sys
from pathlib import Path
from zipfile import BadZipFile

from ..import_image import read_paint
from ..paths import studio_root
from ..styles import EDITIONS
from ..textures import dimensions
from .export import export, group
from .portable import import_project
from .process import process
from .store import project


def arguments(argv=None):
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--root", type=Path, default=studio_root())
    cli.add_argument("--project", default="studio", help="Project ID or active")
    commands = cli.add_subparsers(dest="command", required=True)
    commands.add_parser("list")
    commands.add_parser("open").add_argument("id")
    commands.add_parser("new").add_argument("name")
    commands.add_parser("rename").add_argument("name")
    backup = commands.add_parser(
        "import-project", help="Append an editable source ZIP or browser backup"
    )
    backup.add_argument("path", type=Path)
    backup.add_argument("--new", action="store_true", help="Open as a separate project")
    intake = commands.add_parser("import")
    intake.add_argument("paths", type=Path, nargs="+")
    intake.add_argument("--key", default="")
    for name in ("replace", "revert", "remove", "restore", "bind", "process"):
        command = commands.add_parser(name)
        command.add_argument("id")
        if name == "replace":
            command.add_argument("path", type=Path)
        elif name == "revert":
            command.add_argument("version", type=int)
        elif name == "bind":
            command.add_argument("key", help="Render key, or - to unbind")
        elif name == "process":
            command.add_argument("method", choices=("original", "master", *EDITIONS))
            command.add_argument(
                "--without-textures",
                action="store_true",
                help="Keep a linked key without consulting an installed catalog",
            )
    out = commands.add_parser("export")
    out.add_argument("path", type=Path)
    out.add_argument("--id", action="append")
    out.add_argument(
        "--expect",
        action="append",
        metavar="ID:VERSION:KEY",
        help="Require these exact revisions and bindings for the selected items",
    )
    out.add_argument("--edition", choices=EDITIONS, default="revamp")
    out.add_argument("--runtime", action="store_true")
    out.add_argument(
        "--exact",
        action="store_true",
        help="Package only selected runtime textures and their existing masks",
    )
    out.add_argument(
        "--include-archived",
        action="store_true",
        help="Also preserve archived items in a source ZIP",
    )
    return cli.parse_args(argv)


def check_binding(store, identity, key):
    if not key:
        return
    revision = store.revision(identity)
    if store.item(identity)["kind"] != "image":
        raise ValueError("Only images can replace textures")
    read_paint(store.path(revision["file"]), dimensions(key)).close()


def execute(args):
    root = args.root.expanduser().resolve()
    output = ""
    draft = args.id if args.command == "open" else args.project
    create = args.name if args.command == "new" else None
    if args.command == "import-project" and args.new:
        create = "Imported project"
    with project(
        root, edit=args.command not in ("list", "export"), draft=draft, create=create
    ) as store:
        match args.command:
            case "open":
                store.activate()
            case "rename":
                store.rename(args.name)
            case "import-project":
                name = import_project(store, args.path.expanduser())
                if args.new and name:
                    store.rename(name)
            case "import":
                if args.key:
                    if len(args.paths) != 1:
                        raise ValueError("Bind one source file at a time")
                    group(root, args.key)
                for source in args.paths:
                    identity = store.add(source.expanduser(), args.key)
                    check_binding(store, identity, args.key)
            case "replace":
                store.write(args.id, args.path.expanduser())
                check_binding(store, args.id, store.item(args.id)["key"])
            case "process":
                key = "" if args.without_textures else store.item(args.id)["key"]
                process(store, args.id, args.method, group(root, key))
            case "bind":
                key = "" if args.key == "-" else args.key
                if store.item(args.id)["removed"]:
                    raise ValueError("Restore this item before editing")
                group(root, key)
                check_binding(store, args.id, key)
                store.db.execute("UPDATE items SET key=? WHERE id=?", (key, args.id))
            case "revert":
                store.revert(args.id, args.version)
                check_binding(store, args.id, store.item(args.id)["key"])
            case "remove" | "restore":
                store.item(args.id)
                store.db.execute(
                    "UPDATE items SET removed=? WHERE id=?",
                    (args.command == "remove", args.id),
                )
            case "export":
                output = export(store, root, args)
        return {
            "version": 1,
            "draft": store.draft,
            "projects": store.projects(),
            "items": list(store.items()),
            "output": output,
        }


def main():
    args = arguments()
    try:
        result = execute(args)
    except (ValueError, RuntimeError, OSError, sqlite3.Error, BadZipFile) as exc:
        sys.exit(str(exc))
    print(json.dumps(result, ensure_ascii=True, separators=(",", ":")))


if __name__ == "__main__":
    main()
