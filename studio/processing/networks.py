"""ComfyUI image models with independent, equal-sized batches of RGB crops."""

import os
import sys
from collections import defaultdict
from pathlib import Path

from faithful import MODEL as ANIME

MAX_BATCH = 256
MAX_BATCH_PIXELS = 128 * 1024
MODELS = {
    "anime": ANIME,
    "esrgan": "RealESRGAN_x4plus.safetensors",
    "illustration": "4x_IllustrationJaNai_V1_DAT2_190k.safetensors",
    "ultrasharp": "4x-UltraSharpV2.safetensors",
    "ultralite": "4x-UltraSharpV2_Lite.safetensors",
    "anidat": "2x_AniSD_DC_DAT2_97500.safetensors",
    "aniplk": "2x_AniSD_RealPLKSR_140K.safetensors",
    "span": "2x_ModernSpanimationV1.safetensors",
}


def model_paths(comfy=None, models=None):
    """Share the single-image upscaler's overrides with every edition renderer."""
    tools = Path.home() / "tools"
    checkout = comfy or os.getenv("COMFYUI")
    comfy = Path(checkout or tools / "state/remaster/ComfyUI")
    comfy = comfy.expanduser().resolve()
    models = models or os.getenv("UPSCALE_MODELS")
    if not models:
        nested = comfy / "models/upscale_models"
        models = tools / "models/comfyui/upscale_models"
        if (checkout or not models.is_dir()) and any(
            (nested / name).is_file() for name in MODELS.values()
        ):
            models = nested
    return comfy, Path(models).expanduser().resolve()


def model_python(comfy):
    """Keep the virtual environment path even when python is a symlink."""
    for parent in (comfy, comfy.parent):
        executable = parent / ".venv/bin/python"
        if executable.is_file() and os.access(executable, os.X_OK):
            return str(executable)
    return sys.executable


DEFAULT_COMFY, DEFAULT_MODELS = model_paths()


def load_models(names, comfy, models):
    """Load the selected files through ComfyUI without consuming the caller's CLI."""
    for name in names:
        if not (models / name).is_file():
            raise FileNotFoundError(models / name)
    if str(comfy.resolve()) not in sys.path:
        sys.path.insert(0, str(comfy.resolve()))
    argv = sys.argv
    try:
        sys.argv = argv[:1]
        import folder_paths
        from comfy import model_management
        from comfy_extras.nodes_upscale_model import UpscaleModelLoader
    finally:
        sys.argv = argv
    folder_paths.add_model_folder_path(
        "upscale_models", str(models.resolve()), is_default=True
    )
    loaded = [UpscaleModelLoader.execute(name)[0] for name in names]
    model_management.load_models_gpu(
        [model.patcher for model in loaded], force_full_load=True
    )
    return loaded


class Network:
    """Run one unblended upscaler at its native precision, finishing 2× models at 4×."""

    def __init__(self, edition, comfy=DEFAULT_COMFY, models=DEFAULT_MODELS):
        if edition not in MODELS:
            raise ValueError(f"Unknown network {edition}")
        (self.model,) = load_models([MODELS[edition]], comfy, models)
        if self.model.scale not in (2, 4):
            raise ValueError(f"Unexpected output scale for {edition}")
        self.device = self.model.patcher.load_device

    def _infer(self, images):
        import numpy as np
        import torch
        from PIL import Image

        width, height = images[0].size
        with torch.inference_mode():
            batch = torch.from_numpy(np.stack([np.asarray(image) for image in images]))
            # ComfyUI normalizes the source bytes on the CPU before device transfer.
            pixels = batch.float().div_(255).to(self.device).movedim(-1, 1)
            # The descriptor pads small inputs according to the architecture and
            # crops them before the optional second pass, just like the graph.
            output = self.model(pixels)
            if self.model.scale == 2:
                output = torch.nn.functional.interpolate(
                    output, scale_factor=2, mode="bicubic"
                )
            if output.shape != (len(images), 3, 4 * height, 4 * width):
                raise ValueError(f"Unexpected network output {output.shape}")
            rgb = output.clamp_(0, 1).mul_(255).byte().movedim(1, -1).contiguous()
            return [Image.fromarray(row) for row in rgb.cpu().numpy()]

    def render(self, images, group, interface):
        from comfy import model_management

        buckets = defaultdict(list)
        for key, image in images.items():
            if image.mode != "RGB" or min(image.size) < 1:
                raise ValueError(f"Expected a nonempty RGB image for {key}")
            buckets[image.size].append(key)
        result = {}
        for (width, height), keys in buckets.items():
            dx, dy = self.model.size_requirements.get_padding(width, height)
            pixels = (width + dx) * (height + dy)
            count = max(1, min(MAX_BATCH, MAX_BATCH_PIXELS // pixels))
            start = 0
            while start < len(keys):
                part = keys[start : start + count]
                try:
                    output = self._infer([images[key] for key in part])
                except RuntimeError as error:
                    if len(part) == 1 or not model_management.is_oom(error):
                        raise
                    count = len(part) // 2
                    continue
                result.update(zip(part, output, strict=True))
                start += len(part)
        return result


class FaithfulWorld(Network):
    """Batch the original model-assisted world recipe without mixing tile boundaries."""

    def __init__(self):
        super().__init__("anime")

    def _infer(self, images):
        import numpy as np
        import torch
        from PIL import Image

        from faithful import finish

        with torch.inference_mode():
            batch = torch.from_numpy(np.stack([np.asarray(image) for image in images]))
            source = batch.float().div_(255).movedim(-1, 1)
            scale = torch.nn.functional.interpolate
            nearest = scale(source, scale_factor=4, mode="nearest-exact")
            smooth = scale(source, scale_factor=4, mode="bicubic")
            detail = None
            if min(images[0].size) >= 16:
                detail = self.model(source.to(self.device)).clamp_(0, 1).cpu()
            result = finish(nearest, smooth, detail).movedim(1, -1).contiguous()
            return [Image.fromarray(row) for row in result.numpy()]
