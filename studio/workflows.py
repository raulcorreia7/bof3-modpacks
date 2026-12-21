"""Compare installed ComfyUI scalers on a fixed sample of Enhanced render keys."""

import argparse
import json
import re
import sys
from io import BytesIO
from pathlib import Path
from zipfile import ZipFile, ZipInfo

import numpy as np
from PIL import Image

from texture_pack import padded_pixels

from .app import publish_site
from .project import indexes
from .sources import dimensions

GROUPS = ("party", "lettering", "menus", "title", "map", "woods", "terrain", "battle")


FILTERS = ("nearest-exact", "bicubic", "lanczos")


def graph(method, model, factor, filename):
    """Feed the color scaler and the 4× mask independent inputs."""

    def node(kind, title, **inputs):
        return {"class_type": kind, "inputs": inputs, "_meta": {"title": title}}

    rgb = Path(filename).with_suffix(".rgb.png").name
    nodes = {"1": node("LoadImage", "Paint · padded RGB", image=rgb)}
    image = ["1", 0]
    if model:
        nodes["2"] = node(
            "UpscaleModelLoader", "Choose the matching scale", model_name=model.name
        )
        nodes["3"] = node(
            "ImageUpscaleWithModel",
            "Enlarge colors",
            upscale_model=["2", 0],
            image=image,
        )
        image = ["3", 0]
    if factor != 1:
        nodes["4"] = node(
            "ImageScaleBy",
            f"{factor:g}× {method} · RGB",
            image=image,
            upscale_method=method,
            scale_by=factor,
        )
        image = ["4", 0]
    nodes["6"] = node("LoadImage", "Original RGBA · alpha only", image=filename)
    nodes["7"] = node("MaskToImage", "Source transparency", mask=["6", 1])
    nodes["8"] = node(
        "ImageScaleBy",
        "4× nearest · preserve coverage",
        image=["7", 0],
        upscale_method="nearest-exact",
        scale_by=4.0,
    )
    # Inverting the mask twice can leave a byte just below its intended level.
    # A 1% self-multiply compensates for truncation by less than one level.
    nodes["9"] = node(
        "ImageBlend",
        "8-bit mask precision · keep 0.01",
        image1=["8", 0],
        image2=["8", 0],
        blend_mode="multiply",
        blend_factor=0.01,
    )
    nodes["10"] = node(
        "ImageToMask", "Restore transparency", image=["9", 0], channel="red"
    )
    nodes["11"] = node(
        "JoinImageWithAlpha",
        "4× color + original coverage",
        image=image,
        alpha=["10", 0],
    )
    nodes["5"] = node("PreviewImage", "Download 4× RGBA PNG", images=["11", 0])
    return nodes


def inputs(original):
    """Keep semi-transparent RGB straight and ignore hidden RGB from editors."""
    rgba = np.array(original.convert("RGBA"))
    rgba[rgba[:, :, 3] == 0] = 0
    _, _, rgb = padded_pixels(*original.size, rgba.tobytes())
    return Image.frombytes("RGB", original.size, rgb), original.convert("RGBA")


def recipe(output, name):
    """Reuse the measured scale even when refreshing without ComfyUI installed."""
    if name in FILTERS:
        return name, None, 4
    if not re.fullmatch(r"[a-zA-Z0-9_-]+", name):
        raise ValueError(f"Invalid workflow method {name}")
    saved = json.loads((output / f"{name}.json").read_text())
    model = saved["2"]["inputs"]["model_name"]
    if model != name + ".safetensors":
        raise ValueError(f"Mismatched model for {name}")
    factor = saved["4"]["inputs"]["scale_by"] if "4" in saved else 1
    if factor not in (1, 2):
        raise ValueError(f"Expected a measured 2× or 4× model for {name}")
    return "bicubic", Path(model), factor


def package(path, nodes, rgb, original):
    """Write a portable API request with only the inputs it actually reads."""
    model = nodes["2"]["inputs"]["model_name"] if "2" in nodes else None
    setup = (
        f"Install {model} in models/upscale_models." if model else "No model required."
    )
    note = f"""4× RGBA preview
{setup}
Copy both files from input/ to your ComfyUI input folder, preserving their names.
Edit the .rgb.png for color and the original .png for its alpha only. Keep both
at the same native size. Extend neighboring colors under transparent edges.
The alpha branch repeats native coverage at 4×. Leave node 9 at 0.01.

workflow.api.json is a raw API graph. To queue its wrapped request locally run
curl -H "Content-Type: application/json" --data-binary @prompt.json http://127.0.0.1:8188/prompt
Download the temporary RGBA result from preview node 5 in ComfyUI history.
Preserve the original render key for Studio. The PNG does not carry console blend flags.
"""
    with ZipFile(path, "w") as archive:
        archive.writestr(ZipInfo("README.txt"), note)
        for key, data in [("1", rgb), ("6", original)]:
            file = nodes[key]["inputs"]["image"]
            archive.writestr(ZipInfo("input/" + file), data)
        archive.writestr(ZipInfo("workflow.api.json"), json.dumps(nodes, indent=2))
        archive.writestr(
            ZipInfo("prompt.json"), json.dumps({"prompt": nodes}, indent=2)
        )


def png(image):
    stream = BytesIO()
    image.info.clear()
    image.save(stream, format="PNG")
    return stream.getvalue()


def samples(root):
    for group in GROUPS:
        kind = (
            "portraits"
            if group == "party" and (root / "originals/faithful-portraits-01").exists()
            else group
        )
        files = sorted((root / "originals").glob(f"faithful-{kind}-*/*.png"))
        if not files:
            raise ValueError(f"No originals for {kind}")
        file = max(files, key=lambda p: p.stat().st_size)
        with Image.open(file) as original:
            source, rgba = inputs(original)
            yield group, file.name, source, rgba.getchannel("A")


def run(args, output):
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
        "upscale_models", str(args.models.resolve()), is_default=True
    )
    scale = nodes.ImageScaleBy().upscale
    inputs = list(samples(args.root))
    results = {}
    failures = {}
    for choice in [
        *FILTERS,
        *sorted(args.models.glob("*.safetensors")),
    ]:
        model = choice if isinstance(choice, Path) else None
        name = model.stem if model else choice
        method = "bicubic" if model else choice
        rows = {}
        folder = output / name
        folder.mkdir(exist_ok=True)
        try:
            if model:
                net = UpscaleModelLoader.execute(model.name)[0]
            factor = 4 / net.scale if model else 4
            (output / f"{name}.json").write_text(
                json.dumps(graph(method, model, factor, inputs[0][1]), indent=2)
            )
            with torch.inference_mode():
                for group, file, source, alpha in inputs:
                    image = (
                        torch.from_numpy(np.array(source)).unsqueeze(0).float() / 255
                    )
                    if model:
                        image = ImageUpscaleWithModel.execute(net, image)[0].cpu()
                    if factor != 1:
                        image = scale(image, method, factor)[0]
                    target = Image.fromarray(
                        image[0].clamp(0, 1).mul(255).byte().numpy()
                    )
                    if target.size != tuple(n * 4 for n in source.size):
                        raise ValueError(f"Incorrect scale for {file}")
                    (folder / "edits").mkdir(exist_ok=True)
                    target.save(folder / "edits" / file)
                    small = target.resize(source.size, Image.Resampling.BOX)
                    error = np.abs(np.asarray(source, dtype=float) - np.asarray(small))
                    rows[group] = [
                        file,
                        round(float(error[np.asarray(alpha) > 0].mean()), 2),
                    ]
                    target.putalpha(alpha.resize(target.size, Image.Resampling.NEAREST))
                    target.save(folder / f"{group}.preview.png")
        except (ValueError, RuntimeError, TypeError, KeyError, AttributeError) as exc:
            failures[name] = str(exc)
            print(name, exc, flush=True)
            continue
        results[name] = rows
        print(name, len(rows), flush=True)
    (output / "failures.json").write_text(json.dumps(failures, indent=2))
    (output / "metrics.json").write_text(json.dumps(results, indent=2))
    return results


def audit(comfy, output, extra):
    import comfyui_workflow_templates_json as templates

    inventory = {}
    for source, path in {
        **({"additional": extra} if extra else {}),
        "templates": Path(templates.__path__[0]) / "templates",
        "blueprints": comfy / "blueprints",
        "user": comfy / "user/default/workflows",
    }.items():
        inventory[source] = {}
        for file in sorted(path.rglob("*.json")):
            text = file.read_text()
            inventory[source][str(file.relative_to(path))] = [
                tag
                for tag in (
                    "ImageScaleBy",
                    "ImageUpscaleWithModel",
                    "UpscaleModelLoader",
                    "bicubic",
                    "nearest-exact",
                    "lanczos",
                )
                if tag in text
            ]
    (output / "inventory.json").write_text(json.dumps(inventory, indent=2))
    return {key: len(rows) for key, rows in inventory.items()}


def export_workspaces(output, root, metrics):
    if not metrics:
        return {}
    samples = next(iter(metrics.values()))
    methods = {name: recipe(output, name) for name in metrics}
    originals = root / "originals"
    templates = {}
    for group, (filename, _) in samples.items():
        key = Path(filename)
        if group not in GROUPS or key.name != filename or key.suffix != ".png":
            raise ValueError(f"Unknown workflow sample {group}")
        if any(rows[group][0] != filename for rows in metrics.values()):
            raise ValueError(f"Mismatched texture key for {group}")
        size = dimensions(key.stem)
        source = output / "source" / f"{group}.png"
        if originals.is_dir():
            (source,) = originals.glob(f"faithful-*/{filename}")
        with Image.open(source, formats=("PNG",)) as original:
            if original.size != size or original.mode != "RGBA":
                raise ValueError(f"Expected native RGBA for {filename}")
            rgb, rgba = map(png, inputs(original))
        (output / "source").mkdir(exist_ok=True)
        (output / f"{group}.png").write_bytes(rgb)
        (output / "source" / f"{group}.png").write_bytes(rgba)
        (output / "input").mkdir(exist_ok=True)
        (output / "input" / key.with_suffix(".rgb.png")).write_bytes(rgb)
        (output / "input" / filename).write_bytes(rgba)
        for name, config in methods.items():
            nodes = graph(*config, filename)
            if name not in templates:
                templates[name] = nodes
                (output / f"{name}.json").write_text(json.dumps(nodes, indent=2))
            package(output / name / f"{group}.comfy.zip", nodes, rgb, rgba)
    return templates


def publish(output, root=None):
    metrics = json.loads((output / "metrics.json").read_text())
    templates = export_workspaces(output, root or output.parent, metrics)
    inventory = json.loads((output / "inventory.json").read_text())
    counts = {key: len(rows) for key, rows in inventory.items()}
    indexes.write(output / "templates.json", {"counts": counts, "graphs": templates})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument(
        "--comfy", type=Path, default=Path.home() / "tools/state/remaster/ComfyUI"
    )
    parser.add_argument(
        "--models",
        type=Path,
        default=Path.home() / "tools/models/comfyui/upscale_models",
    )
    parser.add_argument("--extra", type=Path)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--web-only", action="store_true")
    args = parser.parse_args()
    output = args.output or args.root / "workflows"
    if args.web_only:
        publish(output, args.root)
        publish_site(args.root)
        return
    output.mkdir(exist_ok=True)
    sys.path.insert(0, str(args.comfy.resolve()))
    sys.argv = sys.argv[:1]
    run(args, output)
    audit(args.comfy, output, args.extra)
    publish(output, args.root)


if __name__ == "__main__":
    main()
