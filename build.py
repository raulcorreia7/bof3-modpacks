"""Build Enhanced packs from reviewed sources and check every generated profile."""

import argparse
import subprocess
import tomllib
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent
SCRIPT = "scripts/main.luau"


PLUGIN = "scripts/plugin.luau"
RUNTIME = {"nightfall", "teepo"}

PACKS = {
    "ember-hd": ("hd", "light", "comfort", "aurora"),
    "teepo": ("teepo",),
    "nightfall": ("ash", "gilt", "hollow", "eclipse"),
}


def build(luau: Path, output: Path, key: str) -> None:
    root = ROOT / key
    scripts = [SCRIPT, PLUGIN] if key in RUNTIME else [SCRIPT]
    entries = {
        name: (root / name).read_bytes() for name in ("mod.toml", "README.md", *scripts)
    }
    manifest = tomllib.loads(entries["mod.toml"].decode())
    if (
        manifest["id"] != key
        or manifest["edition"] != "enhanced"
        or manifest["scripts"] != scripts
    ):
        raise ValueError(f"Incorrect manifest for {key}")
    if key in RUNTIME:
        source = entries[PLUGIN]
        if (
            len(source) > 8192
            or not source.startswith(b"--!strict\n")
            or b"\0" in source
        ):
            raise ValueError(f"Invalid v1 runtime source for {key}")
    for profile in PACKS[key]:
        name = f"{profile}.toml"
        data = subprocess.check_output([luau, root / SCRIPT, "-a", profile], text=True)
        if data != (root / name).read_text(encoding="utf-8"):
            raise ValueError(f"{name} differs from the Luau output")
        tomllib.loads(data)
        entries[name] = data.encode()
    output.mkdir(parents=True, exist_ok=True)
    pack = output / f"bof3-{key}.pk4"
    with zipfile.ZipFile(pack, "w") as archive:
        for name, content in sorted(entries.items()):
            info = zipfile.ZipInfo(name)
            info.create_system = 3
            info.external_attr = 0o100644 << 16
            archive.writestr(info, content)
    print(pack)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("luau", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    for key in PACKS:
        build(args.luau, args.output, key)
