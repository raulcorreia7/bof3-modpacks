"""Compare installed ComfyUI scalers on a fixed sample of Enhanced render keys."""

import argparse
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image

from texture_pack import padded_rgb

GROUPS = ("party", "lettering", "menus", "title", "map", "woods", "terrain", "battle")


def graph(method, model, factor):
    def node(kind, **inputs):
        return {"class_type": kind, "inputs": inputs}

    nodes = {"1": node("LoadImage", image="capture.png")}
    image = ["1", 0]
    if model:
        nodes["2"] = node("UpscaleModelLoader", model_name=model.name)
        nodes["3"] = node("ImageUpscaleWithModel", upscale_model=["2", 0], image=image)
        image = ["3", 0]
    if factor != 1:
        nodes["4"] = node(
            "ImageScaleBy", image=image, upscale_method=method, scale_by=factor
        )
        image = ["4", 0]
    nodes["5"] = node("SaveImage", images=image, filename_prefix="Enhanced/preview")
    return nodes


def samples(root, output):
    sources = json.loads((root / "sources.json").read_text())
    for group in GROUPS:
        files = sorted((root / "originals").glob(f"faithful-{group}-*/*.png"))
        file = max(files, key=lambda p: p.stat().st_size)
        w, h, rgb = padded_rgb(Path(sources[file.stem]))
        source = Image.frombytes("RGB", (w, h), rgb)
        source.save(output / f"{group}.png")
        with Image.open(file) as original:
            yield group, file.name, source, original.getchannel("A")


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
    inputs = list(samples(args.root, output))
    results = {}
    failures = {}
    for choice in [
        "nearest-exact",
        "bicubic",
        "lanczos",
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
                json.dumps(graph(method, model, factor), indent=2)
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
    return ", ".join(f"{len(v)} {k}" for k, v in inventory.items())


def page(comfy, output, rows, extra):
    counts = audit(comfy, output, extra)
    html = f"""<!doctype html><meta charset=utf-8><title>Enhanced · Workflow comparison</title>
<style>body{{background:#101618;color:#ecede4;font:16px/1.6 system-ui;margin:4vw}}a{{color:#9fe2cb}}
h1,h2{{font-family:Georgia;color:#edc987}}section{{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(290px,100%),1fr));gap:16px}}
article{{background:#1b282b;padding:12px;overflow-wrap:anywhere}}img{{display:block;image-rendering:pixelated;width:100%;height:220px;object-fit:contain;background:#121b1d;margin:8px 0}}
p{{max-width:80ch}}</style>
<a href="../index.html">Enhanced studio</a><h1>ComfyUI · 4× comparison</h1>
<p>Eight samples selected by largest compressed original PNG in each group. Each card shows the original silhouette over padded RGB. Open the image for full size or choose the RGB link for the editable texture.</p>
<p>The number shows mean absolute RGB error on covered source pixels after box downsampling to native resolution, on a 0–255 scale. Lower values preserve native colors more closely. Nearest is the exact reference. This metric cannot judge detail, noise or playback stability.</p>
<p>Each 2× model uses a final bicubic step to reach 4×. To reuse an API graph, put a padded RGB input named capture.png in the ComfyUI input folder and install its named model. For Enhanced, retain the original render key as the filename.</p>
<a href="inventory.json">Local workflow scan</a> · {counts} · <a href="metrics.json">Metrics</a> · <a href="failures.json">Failures</a><p>Workflow names and node matches are indexed. Only the methods below were run.</p>"""
    for group in GROUPS:
        html += f'<h2>{group.title()} · <a href="{group}.png">Input</a></h2><section>'
        for name, metrics in rows.items():
            file, value = metrics[group]
            img = f"{name}/{group}.preview.png"
            html += f'<article>{name}<a href="{img}"><img loading="lazy" src="{img}" alt="{group} {name}"></a>Error {value:.2f} · <a href="{name}/edits/{file}">RGB</a> · <a href="{name}.json">API graph</a></article>'
        html += "</section>"
    (output / "index.html").write_text(html)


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
    args = parser.parse_args()
    output = args.root / "workflows"
    output.mkdir(exist_ok=True)
    sys.path.insert(0, str(args.comfy.resolve()))
    sys.argv = sys.argv[:1]
    page(args.comfy, output, run(args, output), args.extra)


if __name__ == "__main__":
    main()
