"""Index prepared USA dialogue or apply a local edit project to a fresh disc tree."""

import argparse
import json
import re
import shutil
import subprocess
import tempfile
from contextlib import ExitStack
from pathlib import Path

from .. import paths
from .indexes import publish_catalog

BANK = re.compile(r"world(\d{2})_area(\d{3})\.json")
TAG = re.compile(r"\{[^{}]+\}")
END = re.compile(r"\{(?:BOXEND:[0-9a-f]{2}|END)\}\Z")
LIMIT = 0xA000
SECTOR = 2048


def read(file):
    return json.loads(file.read_text(encoding="utf-8"))


def write(file, data):
    file.write_text(
        json.dumps(data, ensure_ascii=False, separators=(",", ":")) + "\n",
        encoding="utf-8",
    )


def command(tool, *args):
    run = subprocess.run([tool, *args], capture_output=True, text=True, check=False)
    if run.returncode:
        raise ValueError(run.stderr.strip() or "bof3 conversion failed")
    return run.stdout


def editable(text):
    return "{RAW:" not in text and bool(END.search(text) and TAG.sub("", text).strip())


def sources(root):
    folder = root / "work/t2-prepared/messages"
    banks = {}
    for file in sorted(folder.glob("*.json")):
        match = BANK.fullmatch(file.name)
        if not match:
            continue
        world, number = match.groups()
        area = int(number)
        if area in banks or file.is_symlink():
            raise ValueError(f"Duplicate or linked area {area}")
        banks[area] = (file, Path(f"BIN/WORLD{world}/AREA{number}.EMI"))
    if not banks:
        raise ValueError("No prepared message banks")
    return banks


def inspect_bank(tool, tree, file, relative, temp):
    archive = tree / relative
    if archive.resolve() != archive.absolute() or not archive.is_file():
        raise ValueError(f"Missing or linked archive {relative}")
    entries = json.loads(command(tool, "emi", "list", "--json", archive))
    rows = [row for row in entries if row["type"] == 0 and row["ram_ptr"] == 0x80010000]
    if len(rows) != 1:
        raise ValueError(f"Expected one message bank in {relative}")
    entry = rows[0]
    with archive.open("rb") as stream:
        stream.seek(entry["offset"])
        payload = stream.read(entry["size"])
    binary = temp / "bank.bin"
    command(tool, "assets", "import", "message", file, "-o", binary)
    if binary.read_bytes() != payload:
        raise ValueError(f"Prepared bank differs from original in {relative}")
    # Re-derive aliases, lengths and control spelling from the exact game bytes.
    canonical = temp / "canonical.json"
    command(tool, "assets", "export", "message", binary, "-o", canonical)
    doc = read(canonical)
    if read(file) != doc:
        raise ValueError(f"Stale prepared metadata in {file.name}")
    return entry["index"], doc


def capacity(size):
    # Keep subsequent EMI entries at or before their original sector.
    return min(LIMIT, ((size + SECTOR - 1) // SECTOR) * SECTOR)


def index(root, tree, tool, temp):
    banks = []
    for area, (file, relative) in sorted(sources(root).items()):
        entry, doc = inspect_bank(tool, tree, file, relative, temp)
        messages = [
            {
                "slot": row["slots"][0],
                "slots": row["slots"],
                "text": row["text"],
                "length": row["length"],
                "editable": editable(row["text"]),
            }
            for row in doc["messages"]
        ]
        banks.append(
            {
                "area": area,
                "file": file.name,
                "entry": entry,
                "bankBytes": doc["size"],
                "limit": capacity(doc["size"]),
                "messages": messages,
            }
        )
    return {"version": 1, "banks": banks}


def changes(project):
    if (
        not isinstance(project, dict)
        or set(project) != {"version", "changes"}
        or type(project["version"]) is not int
        or project["version"] != 1
        or not isinstance(project["changes"], list)
        or not project["changes"]
    ):
        raise ValueError("Expected a version 1 project with changes")
    result = {}
    for change in project["changes"]:
        if not isinstance(change, dict) or set(change) != {"area", "slot", "text"}:
            raise ValueError("Each change needs area, slot and text")
        area, slot, text = change["area"], change["slot"], change["text"]
        if (
            type(area) is not int
            or type(slot) is not int
            or min(area, slot) < 0
            or not isinstance(text, str)
        ):
            raise ValueError("Expected nonnegative integer area and slot, and a string")
        bank = result.setdefault(area, {})
        if slot in bank:
            raise ValueError(f"Duplicate area {area} slot {slot}")
        bank[slot] = text
    return result


def revise(doc, edits):
    rows = {row["slots"][0]: row for row in doc["messages"]}
    report = []
    for slot, text in edits.items():
        if slot not in rows:
            raise ValueError(
                f"Slot {slot} is empty, unknown or an alias. Use the first shared slot"
            )
        row = rows[slot]
        original = row["text"]
        if not editable(original):
            raise ValueError(f"Slot {slot} is read-only")
        if TAG.findall(text) != TAG.findall(original) or not editable(text):
            raise ValueError(f"Preserve controls and nonempty text in slot {slot}")
        if not re.fullmatch(r"[a-zA-Z0-9(),.?!+，'： -]+", TAG.sub("", text)):
            raise ValueError(f"Unsupported glyph in slot {slot}")
        row["text"] = text
        report.append({"slot": slot, "slots": row["slots"]})
    return report


def patch_bank(tool, tree, file, relative, temp, edits):
    entry, doc = inspect_bank(tool, tree, file, relative, temp)
    report = revise(doc, edits)
    edited = temp / "edited.json"
    write(edited, doc)
    binary = temp / "edited.bin"
    command(tool, "assets", "import", "message", edited, "-o", binary)
    size = binary.stat().st_size
    limit = capacity(doc["size"])
    if size > limit:
        raise ValueError(f"{file.name} needs {size} bytes, limit {limit}")
    check = temp / "check.json"
    command(tool, "assets", "export", "message", binary, "-o", check)
    rebuilt = read(check)
    if rebuilt["slots"] != doc["slots"] or [m["text"] for m in rebuilt["messages"]] != [
        m["text"] for m in doc["messages"]
    ]:
        raise ValueError(f"Changed encoding or aliases in {file.name}")
    original = tree / relative
    target = temp / relative.name
    command(
        tool,
        "assets",
        "import",
        "emi",
        original,
        "--entry",
        f"{entry}={binary}",
        "-o",
        target,
    )
    if target.stat().st_size > original.stat().st_size:
        raise ValueError(f"Archive exceeds original allocation for {relative}")
    check_payload = temp / "stored.bin"
    command(tool, "emi", "extract", target, str(entry), "-o", check_payload)
    if check_payload.read_bytes() != binary.read_bytes():
        raise ValueError(f"Rebuilt archive differs from encoded bank for {relative}")
    return {
        "entry": entry,
        "bankBytes": size,
        "archive": relative.as_posix(),
        "changes": report,
    }


def copy_disc(tree, stage):
    # Only game data belongs in the playable tree. Leave local tools and drafts behind.
    stage.mkdir(mode=0o700)
    for name in ("SLUS_004.22", "SYSTEM.CNF", "BIN", "LOGO"):
        source = tree / name
        if source.is_symlink() or any(p.is_symlink() for p in source.rglob("*")):
            raise ValueError(f"Linked disc content under {name}")
        if name in ("BIN", "LOGO"):
            shutil.copytree(source, stage / name, copy_function=shutil.copyfile)
        else:
            shutil.copyfile(source, stage / name)


def check(root, tree, tool, temp, project):
    banks = sources(root)
    records = []
    for area, edits in sorted(changes(project).items()):
        if area not in banks:
            raise ValueError(f"Unknown area {area}")
        file, relative = banks[area]
        record = patch_bank(tool, tree, file, relative, temp, edits)
        records.append(dict(area=area, **record))
    return {"version": 1, "banks": records}


def build(root, tree, tool, temp, project):
    report = check(root, tree, tool, temp, project)
    stage = temp / "disc"
    copy_disc(tree, stage)
    for record in report["banks"]:
        archive = Path(record["archive"])
        (temp / archive.name).replace(stage / archive)
    write(stage / "studio-dialogue.json", report)
    return stage


def publish_index(data, output, web):
    files = {output: json.dumps(data, ensure_ascii=False, separators=(",", ":"))}
    if web:
        if output.suffix != ".json":
            raise ValueError("--web requires a .json output")
        files[output.with_suffix(".js")] = f"window.dialogueData={files[output]};"
    with ExitStack() as rollback:
        for path, text in files.items():
            with path.open("x", encoding="utf-8") as stream:
                rollback.callback(path.unlink, missing_ok=True)
                path.chmod(0o600)
                stream.write(text + "\n")
        rollback.pop_all()


def main(argv=None):
    cli = argparse.ArgumentParser(description=__doc__)
    commands = cli.add_subparsers(dest="action", required=True)
    for name in ("index", "refresh", "check", "build"):
        cmd = commands.add_parser(name)
        cmd.add_argument("root", type=Path)
        if name == "index":
            cmd.add_argument(
                "--web",
                action="store_true",
                help="Also emit a browser script next to the index",
            )
        elif name != "refresh":
            cmd.add_argument("edits", type=Path)
        if name in ("index", "build"):
            cmd.add_argument("output", type=Path)
        cmd.add_argument("--tree", type=Path)
        cmd.add_argument("--tool", type=Path)
    args = cli.parse_args(argv)
    root = args.root.expanduser().resolve()
    tree = (
        (args.tree or paths.tree() or root / "work/t1-extracted/disc")
        .expanduser()
        .resolve()
    )
    tool = paths.bof3_tool(args.tool)
    if not tool:
        cli.error("Supply the bof3 assets CLI with --tool")
    try:
        if args.action == "refresh":
            if (root / "dialogue").resolve().is_relative_to(tree):
                raise ValueError("Keep the editor catalog outside the source disc")
            with tempfile.TemporaryDirectory() as tmp:
                data = index(root, tree, tool, Path(tmp))
                publish_catalog(root / "dialogue", data)
            return
        if args.action == "check":
            with tempfile.TemporaryDirectory() as tmp:
                report = check(root, tree, tool, Path(tmp), read(args.edits))
                print(json.dumps(report))
            return
        output = args.output.expanduser().absolute()
        if (
            output.is_symlink()
            or output.exists()
            or output.resolve().is_relative_to(tree)
        ):
            raise ValueError("Choose a fresh output outside the source disc")
        output.parent.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
            temp = Path(tmp)
            if args.action == "index":
                publish_index(index(root, tree, tool, temp), output, args.web)
            else:
                build(root, tree, tool, temp, read(args.edits)).rename(output)
    except (ValueError, OSError, KeyError, TypeError) as error:
        cli.error(str(error))


if __name__ == "__main__":
    main()
