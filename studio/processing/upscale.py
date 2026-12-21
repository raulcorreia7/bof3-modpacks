"""Upscale one local PNG with ComfyUI to four times its native resolution."""

import argparse
import os
import sys
from pathlib import Path


def upscale(method: str, source: Path, output: Path):
    from PIL import Image

    with Image.open(source, formats=("PNG",)) as image:
        if image.n_frames != 1:
            raise ValueError("Select one PNG frame")
        rgba = image.convert("RGBA")
    home = Path.home() / "tools"
    comfy = Path(os.getenv("COMFYUI", home / "state/remaster/ComfyUI"))
    models = Path(os.getenv("UPSCALE_MODELS", home / "models/comfyui/upscale_models"))
    sys.path.insert(0, str(comfy.resolve()))
    sys.argv = sys.argv[:1]
    import folder_paths
    import nodes
    import numpy as np
    import torch

    with torch.inference_mode():
        pixels = (
            torch.from_numpy(np.array(rgba.convert("RGB"))).unsqueeze(0).float() / 255
        )
        factor = 4
        if method not in ("nearest-exact", "bicubic", "lanczos"):
            from comfy_extras.nodes_upscale_model import (
                ImageUpscaleWithModel,
                UpscaleModelLoader,
            )

            name = method + ".safetensors"
            if Path(name).name != name or not (models / name).is_file():
                raise ValueError(f"Missing local model {name}")
            folder_paths.add_model_folder_path(
                "upscale_models", str(models.resolve()), is_default=True
            )
            model = UpscaleModelLoader.execute(name)[0]
            pixels = ImageUpscaleWithModel.execute(model, pixels)[0].cpu()
            factor = 4 / model.scale
            method = "bicubic"
        if factor != 1:
            pixels = nodes.ImageScaleBy().upscale(pixels, method, factor)[0]
        result = Image.fromarray(pixels[0].clamp(0, 1).mul(255).byte().numpy())
    if result.size != tuple(n * 4 for n in rgba.size):
        raise ValueError("Unexpected output dimensions")
    result.putalpha(rgba.getchannel("A").resize(result.size, Image.Resampling.NEAREST))
    with output.open("xb") as file:
        result.save(file, format="PNG")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "method",
        help="nearest-exact, bicubic, lanczos or a local safetensors model stem",
    )
    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    upscale(args.method, args.source, args.output)


if __name__ == "__main__":
    main()
