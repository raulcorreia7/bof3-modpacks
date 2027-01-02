"""Rebuild interface textures and display profiles from a faithful base release."""

import argparse
import shutil
import sys
import tempfile
import zipfile
from pathlib import Path

from faithful import PRESET, catalog
from pack_writer import iter_packs, write_pack
from texture_pack import padded_rgb, write_rgb_png

from .sources import consolidate, load_sources

INTERFACE = {"title", "lettering", "menus", "party", "shop", "icons", "portraits"}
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
    if (build / "sources.json").is_file():
        return load_sources(build / "sources.json")
    captures = {p.stem: str(p.resolve()) for p in (build / "captures").rglob("*.bin")}
    if not captures:
        raise ValueError("No render captures found under captures/")
    return captures


def upscale(path, temp, scale=None):
    width, height, rgb = padded_rgb(path)
    if scale is None:
        from PIL import Image

        from .processing.treatment import portable_bicubic

        image = portable_bicubic(Image.frombytes("RGB", (width, height), rgb))
        write_rgb_png(temp, *image.size, image.tobytes())
        return temp.read_bytes()

    import torch

    pixels = torch.frombuffer(bytearray(rgb), dtype=torch.uint8)
    tensor = pixels.float().reshape(1, height, width, 3) / 255
    image = scale(tensor, "bicubic", 4.0)[0].clamp(0, 1).mul(255).byte()
    write_rgb_png(temp, 4 * width, 4 * height, image.numpy().tobytes())
    return temp.read_bytes()


def build_packs(base, output, captures, scale=None):
    output.mkdir(parents=True)
    with tempfile.TemporaryDirectory() as folder:
        temp = Path(folder) / "scaled.png"
        for path in iter_packs(base, "faithful-"):
            group = path.stem.split("-")[1]
            if group in PROFILES:
                continue
            if group not in INTERFACE:
                shutil.copyfile(path, output / path.name)
                continue
            with zipfile.ZipFile(path) as archive:
                entries = {
                    name: upscale(Path(captures[Path(name).stem]), temp, scale)
                    if name.startswith("media/render/") and name.endswith(".png")
                    else archive.read(name)
                    for name in archive.namelist()
                }
            write_pack(output / path.name, entries)
    for name, quality in PROFILES.items():
        manifest = f'api_version = 1\nid = "faithful-{name}"\nname = "Faithful {name.title()}"\nprofile = "profile.toml"\n'
        write_pack(
            output / f"faithful-{name}.zip",
            {"mod.toml": manifest.encode(), "profile.toml": profile(quality)},
        )
    catalog(output)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("build", type=Path)
    parser.add_argument(
        "comfy",
        nargs="?",
        type=Path,
        help="Optional ComfyUI checkout for ImageScaleBy. Defaults to portable bicubic.",
    )
    parser.add_argument("root", type=Path)
    args = parser.parse_args()
    base = args.build / "base/packs"
    if not base.is_dir():
        base = args.build / "editions/faithful/packs"
    if not base.is_dir():
        raise FileNotFoundError(f"No Faithful packs in {args.build}")
    output = args.root / "editions/faithful/packs"
    if output.exists():
        raise FileExistsError(output)
    scale = None
    if args.comfy:
        sys.path.insert(0, str(args.comfy.resolve()))
        # ComfyUI can parse process arguments on import.
        sys.argv = sys.argv[:1]
        import nodes

        scale = nodes.ImageScaleBy().upscale
    captures = consolidate(args.root, sources(args.build), copy=True)
    build_packs(base, output, captures, scale)


if __name__ == "__main__":
    main()
