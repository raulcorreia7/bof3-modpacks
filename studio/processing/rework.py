"""Apply learned line and surface detail without transferring the model's color grade."""

from collections import defaultdict

import numpy as np
from PIL import Image

from .networks import DEFAULT_COMFY, DEFAULT_MODELS, MODELS, load_models
from .reconstruct import hd, lettering


class Rework:
    """Batch equal-sized draws independently to keep neighboring atlas art out."""

    def __init__(self, comfy=DEFAULT_COMFY, models=DEFAULT_MODELS):
        import torch

        self.networks = load_models(
            [MODELS["anime"], MODELS["ultralite"]], comfy, models
        )
        if any(model.scale != 4 for model in self.networks):
            raise ValueError("Both Rework networks must output 4× RGB")
        self.device = self.networks[0].patcher.load_device
        self.torch = torch

    def _infer(self, images, group, interface):
        torch = self.torch
        with torch.inference_mode():
            batch = np.stack([np.asarray(image) for image in images])
            pixels = (
                torch.from_numpy(batch).to(self.device).movedim(-1, 1).float() / 255
            )
            lines, surfaces = [model(pixels).clamp(0, 1) for model in self.networks]
            if group in {
                "sprites",
                "enemies",
                "heroes",
                "forms",
                "battle",
                "portraits",
            }:
                surface_mix, gain = 0.27, 0.72
            elif interface:
                surface_mix, gain = 0.42, 0.46
            else:
                surface_mix, gain = 0.72, 0.54
            detail = lines.lerp(surfaces, surface_mix)
            base = torch.from_numpy(
                np.stack([np.asarray(hd(image)) for image in images])
            )
            base = base.to(self.device).movedim(-1, 1).float() / 255
            delta = detail - base
            # Anchor broad shading to the source. Keep model corrections local and bounded.
            drift = torch.nn.functional.avg_pool2d(
                delta, 9, stride=1, padding=4, count_include_pad=False
            )
            detail = delta - drift
            # Keep fine shading. Limit new color around thin ink and avoid
            # texture on uniform fields, even when a network invents it.
            luma = (
                detail[:, :1] * 0.299 + detail[:, 1:2] * 0.587 + detail[:, 2:] * 0.114
            )
            detail = detail.lerp(luma.expand_as(detail), 0.52)
            pool = torch.nn.functional.max_pool2d
            high = pool(base, 5, stride=1, padding=2)
            low = -pool(-base, 5, stride=1, padding=2)
            limit = (high - low).mul(0.52).clamp_max(0.22)
            result = base + detail.clamp(-limit, limit) * gain
            output = (
                result.clamp(0, 1).mul(255).round().byte().movedim(1, -1).cpu().numpy()
            )
        return [Image.fromarray(row) for row in output]

    def render(self, images, group, interface):
        result = {}
        buckets = defaultdict(list)
        for key, image in images.items():
            if group == "lettering" or min(image.size) < 6:
                result[key] = lettering(image)
            elif all(lo == hi for lo, hi in image.getextrema()):
                result[key] = image.resize(tuple(n * 4 for n in image.size))
            else:
                buckets[image.size].append(key)
        for (w, h), keys in buckets.items():
            count = max(1, min(128, 65536 // (w * h)))
            for start in range(0, len(keys), count):
                part = keys[start : start + count]
                output = self._infer([images[key] for key in part], group, interface)
                result.update(zip(part, output, strict=True))
        return result
