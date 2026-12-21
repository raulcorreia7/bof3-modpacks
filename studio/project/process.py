"""Reusable, local media transforms. Every pass starts from a human revision."""

import os
import subprocess
import sys
import tempfile
from importlib.util import find_spec
from pathlib import Path

from ..styles import EDITIONS

CPU_METHODS = (
    "faithful",
    "revamp",
    "remaster",
    "hd",
    "bicubic",
    "lanczos",
    "contours",
    "fusion",
    "ink",
    "silk",
    "clarity",
)


def image4x(image, method, group=""):
    from PIL import Image

    from ..processing.reconstruct import edge_colors
    from ..processing.treatment import Treatment, portable_bicubic

    if image.format != "PNG" or image.n_frames != 1:
        raise ValueError("Process a single PNG frame")
    rgba = image.convert("RGBA")
    if method == "bicubic":
        pixels = portable_bicubic(edge_colors(rgba))
    else:
        pixels = Treatment(method).render({"input": rgba}, group)["input"]
    pixels.putalpha(rgba.getchannel("A").resize(pixels.size, Image.Resampling.NEAREST))
    return pixels


def transform(source, target, method, group):
    if method == "master":
        from ..media.mastering import Settings, render
        from .mix import digest

        signature = digest(source)
        with tempfile.TemporaryDirectory(dir=target.parent) as temp:
            folder = Path(temp)
            (folder / "engine").mkdir()
            (folder / "master").mkdir()
            render(folder, (signature, (source, signature, None)), Settings())
            (folder / "master" / (signature + ".flac")).replace(target)
        return
    from PIL import Image

    gpu_method = method not in CPU_METHODS
    if gpu_method and find_spec("torch") is None:
        interpreter = (
            Path(
                os.environ.get(
                    "COMFY_PYTHON",
                    Path.home() / "tools/state/remaster/.venv/bin/python",
                )
            )
            .expanduser()
            .absolute()
        )
        if not interpreter.is_file() or interpreter == Path(sys.executable).absolute():
            raise ValueError("Set COMFY_PYTHON to the ComfyUI interpreter")
        # A virtual environment can share the same interpreter inode as the host.
        cmd = [
            interpreter,
            "-m",
            "studio.project.process",
            source,
            target,
            method,
            group,
        ]
        try:
            result = subprocess.run(
                cmd, capture_output=True, text=True, check=False, timeout=300
            )
        except subprocess.TimeoutExpired as error:
            raise ValueError("ComfyUI worker timed out") from error
        if result.returncode:
            details = result.stderr.strip().splitlines()
            raise ValueError(details[-1] if details else "ComfyUI worker failed")
        return
    with Image.open(source, formats=("PNG",)) as image:
        pixels = image4x(image, method, group)
    pixels.save(target, compress_level=2)


def process(store, identity, method, group):
    current = store.revision(identity)
    base = store.revision(identity, current["input"])
    path = store.path(base["file"])
    if method == "original":
        store.revert(identity, base["version"])
        return
    if method == "master":
        if store.item(identity)["kind"] != "audio":
            raise ValueError("Choose a recording for the audio master")
        suffix = ".flac"
    elif method in EDITIONS and path.suffix == ".png":
        suffix = ".png"
    else:
        raise ValueError("Choose a PNG source to upscale")
    with tempfile.TemporaryDirectory(dir=store.folder) as work:
        result = Path(work) / ("result" + suffix)
        transform(path, result, method, group)
        store.write(identity, result, method, base["version"])


if __name__ == "__main__":
    transform(Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3], sys.argv[4])
