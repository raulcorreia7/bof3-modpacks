"""Start the local Enhanced binary with exactly one display profile."""

import argparse
import hashlib
import json
import shutil
import subprocess
import tempfile
from contextlib import contextmanager
from pathlib import Path

from .build import PROFILES
from .styles import EDITIONS, edition_root
from .verify import verify_pack

PROJECT = Path(__file__).resolve().parents[2]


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
    with tempfile.TemporaryDirectory() as work:
        for name in ids:
            file = name + ".pk4"
            source = overrides.get(file, packs / file)
            target = Path(work) / file
            try:
                target.hardlink_to(source)
            except OSError:
                shutil.copyfile(source, target)
        for path in addons:
            shutil.copyfile(path, Path(work) / path.name)
        yield Path(work)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--binary",
        type=Path,
        default=PROJECT / "enhanced/build/linux-x64/bin/bof3-enhanced",
    )
    parser.add_argument("--disc", type=Path)
    parser.add_argument("--packs", type=Path)
    parser.add_argument("--edition", choices=EDITIONS, default="faithful")
    parser.add_argument(
        "--wide", choices=("off", "auto", "16_10", "16_9", "18_9", "21_9")
    )
    parser.add_argument("--override", action="append", type=Path, default=[])
    parser.add_argument(
        "--addon",
        action="append",
        default=[],
        choices=sorted(
            path.name
            for path in (Path(__file__).resolve().parents[1] / "packs").glob("*")
            if (path / "mod.toml").is_file()
        ),
    )
    parser.add_argument(
        "--addons-dir", type=Path, default=Path.home() / "bof3-studio/addons"
    )
    parser.add_argument("--group", action="append", default=[])
    parser.add_argument("--profile", choices=PROFILES, default=None)
    parser.add_argument(
        "--motion", choices=("off", "standard", "smooth", "fluid"), default=None
    )
    parser.add_argument("extra", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    if not args.disc:
        discs = list((PROJECT / "decomp/inputs/external").glob("*USA*.cue"))
        if len(discs) != 1:
            parser.error("Choose a disc with --disc")
        args.disc = discs[0]
    args.packs = (
        args.packs or edition_root(Path.home() / "bof3-studio", args.edition) / "packs"
    )
    args.profile = args.profile or ("4x" if args.edition == "faithful" else "balanced")
    ids = select(args.packs, args.profile, args.group, args.edition)
    cmd = [args.binary, "--mods-dir", args.packs, "--internal-res", "4"]
    if args.wide:
        cmd.extend(
            ["--set", f"video.widescreen={args.wide}", "--set", "video.aspect=display"]
        )
    if args.motion:
        cmd.extend(["--set", f"video.motion_interpolation={args.motion}"])
        if args.motion != "off":
            cmd.extend(["--set", "video.precise_geometry=true"])
    addons = [args.addons_dir / (name + ".pk4") for name in dict.fromkeys(args.addon)]
    for name in [*ids, *(p.stem for p in addons)]:
        cmd.extend(["--mod", name])
    print(
        f"{args.edition} • {len(ids) - 1} packs verified, profile {args.profile}, motion {args.motion or 'profile default'}",
        flush=True,
    )
    with overlay(args.packs, ids, args.override, addons) as folder:
        cmd[2] = folder
        subprocess.run([*cmd, *args.extra[1:], args.disc], check=True)


if __name__ == "__main__":
    main()
