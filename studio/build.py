"""Rebuild interface textures and display profiles from a faithful base release."""

import argparse
import json
import shutil
import sys
import tempfile
import zipfile
from pathlib import Path

from faithful import PRESET, catalog
from pack_writer import write_pack
from texture_pack import padded_rgb, write_rgb_png

INTERFACE = {"title", "lettering", "menus", "party", "shop"}
PROFILES = {"4x": "off", "balanced": "low", "radiant": "high"}


def profile(quality):
    settings = PRESET.replace(b"internal_res = 2", b"internal_res = 4")
    if quality != "off":
        settings += f"""
[display.atmosphere]
radiance_cascades = "{quality}"
light_intensity = 55
light_reach = 65
glow_colors = [0xFFB521, 0xEFA521, 0xE78C21, 0xEFC652]
""".encode()
    return settings


def sources(build):
    captures = {p.stem: str(p.resolve()) for p in (build / "captures").rglob("*.bin")}
    if not captures:
        raise ValueError("No render captures found under captures/")
    return captures


def upscale(path, temp, scale):
    import torch

    width, height, rgb = padded_rgb(path)
    pixels = torch.frombuffer(bytearray(rgb), dtype=torch.uint8)
    tensor = pixels.float().reshape(1, height, width, 3) / 255
    image = scale(tensor, "bicubic", 4.0)[0].clamp(0, 1).mul(255).byte()
    write_rgb_png(temp, 4 * width, 4 * height, image.numpy().tobytes())
    return temp.read_bytes()


def build_packs(base, output, captures, scale):
    output.mkdir(parents=True)
    with tempfile.TemporaryDirectory() as folder:
        temp = Path(folder) / "scaled.png"
        for path in sorted(base.glob("faithful-*.pk4")):
            group = path.stem.split("-")[1]
            if group in PROFILES:
                continue
            if group not in INTERFACE:
                shutil.copyfile(path, output / path.name)
                continue
            with zipfile.ZipFile(path) as archive:
                entries = {
                    name: upscale(Path(captures[Path(name).stem]), temp, scale)
                    if name.endswith(".png")
                    else archive.read(name)
                    for name in archive.namelist()
                }
            write_pack(output / path.name, entries)
    for name, quality in PROFILES.items():
        manifest = f'api_version = 1\nid = "faithful-{name}"\nname = "Faithful {name.title()}"\nprofile = "profile.toml"\n'
        write_pack(
            output / f"faithful-{name}.pk4",
            {"mod.toml": manifest.encode(), "profile.toml": profile(quality)},
        )
    catalog(output)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("build", type=Path)
    parser.add_argument("comfy", type=Path)
    parser.add_argument("root", type=Path)
    args = parser.parse_args()
    args.root.mkdir(parents=True, exist_ok=True)
    captures = sources(args.build)
    (args.root / "sources.json").write_text(json.dumps(captures))
    sys.path.insert(0, str(args.comfy.resolve()))
    # ComfyUI can parse process arguments on import.
    sys.argv = sys.argv[:1]
    import nodes

    build_packs(
        args.build / "base/packs",
        args.root / "editions/faithful/packs",
        captures,
        nodes.ImageScaleBy().upscale,
    )


if __name__ == "__main__":
    main()
