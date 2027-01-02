# SPDX-License-Identifier: LicenseRef-MITNC-1.0
"""Build independent Enhanced texture packs from ordered capture groups."""

import argparse
import hashlib
import json
import re
import sys
import zipfile
from pathlib import Path

from pack_writer import iter_packs, write_pack
from texture_pack import capture_key, padded_rgb, write_rgb_png

MODEL = "RealESRGAN_x4plus_anime_6B.safetensors"
PRESET = b"""schema_version = 1

[display.resolution]
internal_res = 2

[display.rendering]
texture_scale = "4x"
texture_policy = "all"
"""


def capture_info(path):
    info = json.loads(path.with_suffix(".json").read_bytes())
    pixels = path.read_bytes()
    width, height = info["width"], info["height"]
    key = capture_key(width, height, pixels)
    if key != path.stem or info["id"] != key or len(pixels) != width * height * 4:
        raise ValueError(f"Capture mismatch {path}")
    return info


def collect(groups):
    sources = {}
    for group, directory in groups:
        if not re.fullmatch("[a-z][a-z0-9-]{0,30}", group):
            raise ValueError(f"Invalid group {group}")
        paths = sorted(directory.glob("*.bin"))
        if not paths:
            raise ValueError(f"No textures in {directory}")
        for path in paths:
            if path.stem in sources:
                continue
            info = capture_info(path)
            font = info["page_x"] == 960 and info["page_y"] == 0 and info["bpp"] == 0
            sources[path.stem] = ("lettering" if font else group, path)
    return sources


def finish(nearest, smooth, detail=None, *, lettering=False):
    """Cap learned detail to a quarter of ten percent of the channel range."""
    result = nearest.lerp(smooth.clamp(0, 1), 0.30 if lettering else 0.70)
    if detail is not None:
        result += (detail - result).clamp(-0.10, 0.10) * 0.25
    return (result.clamp(0, 1) * 255).round().byte()


def renderer(comfy, models):
    sys.path.insert(0, str(comfy.resolve()))
    import folder_paths
    import nodes
    import torch
    from comfy import utils
    from comfy_extras.nodes_upscale_model import (
        ImageUpscaleWithModel,
        UpscaleModelLoader,
    )

    utils.PROGRESS_BAR_ENABLED = False
    folder_paths.add_model_folder_path(
        "upscale_models", str(models.resolve()), is_default=True
    )
    model = UpscaleModelLoader.execute(MODEL)[0]
    scale = nodes.ImageScaleBy().upscale

    @torch.inference_mode()
    def render(path, output, lettering):
        width, height, rgb = padded_rgb(path)
        source = torch.frombuffer(bytearray(rgb), dtype=torch.uint8)
        source = source.reshape(1, height, width, 3).float() / 255
        nearest = scale(source, "nearest-exact", 4)[0]
        smooth = scale(source, "bicubic", 4)[0]
        detail = None
        if not lettering and min(width, height) >= 16:
            detail = ImageUpscaleWithModel.execute(model, source)[0].cpu()
        pixels = finish(nearest, smooth, detail, lettering=lettering).numpy().tobytes()
        write_rgb_png(output, width * 4, height * 4, pixels)

    return render


def package(output, label, entries):
    mod_id = f"faithful-{label}"
    name = "Faithful " + label.replace("-", " ").title()
    payload = (
        'profile = "profile.toml"' if "profile.toml" in entries else "textures = true"
    )
    manifest = f'schema = 1\nid = "{mod_id}"\nname = "{name}"\ncategory = "textures"\n{payload}\n'
    path = output / f"{mod_id}.zip"
    write_pack(path, {"mod.toml": manifest.encode(), **entries})
    print(path, len(entries), flush=True)


def pack_group(output, group, paths, part=1):
    entries = {}
    size = 0
    for path in sorted(paths):
        data = path.read_bytes()
        if len(entries) >= 900 or size + len(data) > 8 * 1024**2:
            package(output, f"{group}-{part:02}", entries)
            entries = {}
            size = 0
            part += 1
        entries[f"media/render/{path.name}"] = data
        size += len(data)
    if entries:
        package(output, f"{group}-{part:02}", entries)


def existing_keys(directory):
    keys = set()
    packs = iter_packs(directory, "faithful-")
    if not packs:
        raise ValueError(f"No Faithful packs in {directory}")
    for path in packs:
        with zipfile.ZipFile(path) as archive:
            for name in archive.namelist():
                if name.startswith("media/render/") and name.endswith(".png"):
                    keys.add(Path(name).stem)
    return keys


def catalog(output, prefix="faithful"):
    records = []
    for path in iter_packs(output, f"{prefix}-"):
        with zipfile.ZipFile(path) as archive:
            textures = [
                Path(name).stem
                for name in archive.namelist()
                if name.startswith("media/render/") and name.endswith(".png")
            ]
        records.append(
            {
                "file": path.name,
                "bytes": path.stat().st_size,
                "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
                "textures": textures,
            }
        )
    (output / "catalog.json").write_text(
        json.dumps({"version": 1, "scale": 4, "packs": records}, indent=2) + "\n"
    )
    with (output / "SHA256SUMS.txt").open("w") as checksums:
        for record in records:
            print(record["sha256"], record["file"], sep="  ", file=checksums)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("comfy", type=Path)
    parser.add_argument("models", type=Path)
    parser.add_argument("work", type=Path)
    parser.add_argument("groups", nargs="+", metavar="GROUP=CAPTURES")
    parser.add_argument(
        "--extend", type=Path, help="Omit keys already in this pack directory"
    )
    args = parser.parse_args()
    sources = collect(
        (key, Path(value))
        for key, value in (item.split("=", 1) for item in args.groups)
    )
    if args.extend:
        for key in existing_keys(args.extend):
            sources.pop(key, None)
        if not sources:
            print("All captures already covered")
            return
    output = args.work / "packs"
    images = args.work / "images"
    output.mkdir(parents=True)
    images.mkdir()
    render = renderer(args.comfy, args.models)
    if not args.extend:
        package(output, "4x", {"profile.toml": PRESET})
    groups = {}
    for group, path in sources.values():
        groups.setdefault(group, []).append(path)
    for group, paths in groups.items():
        for path in paths:
            render(path, images / f"{path.stem}.png", group == "lettering")
        if args.extend:
            last = max(
                (
                    int(p.stem.split("-")[-1])
                    for p in iter_packs(args.extend, f"faithful-{group}-")
                    if p.stem.rsplit("-", 1)[0] == f"faithful-{group}"
                    and p.stem.split("-")[-1].isdigit()
                ),
                default=0,
            )
        else:
            last = 0
        pack_group(output, group, [images / f"{p.stem}.png" for p in paths], last + 1)
    catalog(output)


if __name__ == "__main__":
    main()
