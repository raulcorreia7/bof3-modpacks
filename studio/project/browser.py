"""Ephemeral project operations for the LAN editor. No server-side project writes."""

import base64
import re
from io import BytesIO

from PIL import Image

from ..textures import dimensions
from .export import group, runtime
from .process import CPU_METHODS, image4x


def single(options, name, default=""):
    (value,) = options.get(name, [default])
    return value


def png(data, size):
    try:
        image = Image.open(BytesIO(data), formats=("PNG",))
        if max(image.size) > size or image.n_frames != 1:
            image.close()
            raise ValueError(f"Choose a single PNG frame up to {size} pixels per axis")
        return image
    except (OSError, Image.DecompressionBombError) as err:
        raise ValueError("Invalid PNG") from err


def preview(root, options, data):
    method = single(options, "method")
    key = single(options, "key")
    if set(options) - {"method", "key"} or method not in CPU_METHODS:
        raise ValueError("Choose a local image treatment")
    with png(data, 1024) as image:
        result = image4x(image, method, group(root, key))
    stream = BytesIO()
    result.save(stream, format="PNG", compress_level=2)
    return stream


def export(root, options, recipe, work):
    exact = single(options, "exact", "0")
    if (
        set(options) - {"edition", "exact"}
        or "edition" not in options
        or exact not in ("0", "1")
        or not isinstance(recipe, dict)
        or set(recipe) != {"version", "items"}
        or type(recipe["version"]) is not int
        or recipe["version"] != 1
        or not isinstance(recipe["items"], list)
        or not 1 <= len(recipe["items"]) <= 128
    ):
        raise ValueError("Select between one and 128 texture edits")
    inputs = {}
    pixels = 0
    for item in recipe["items"]:
        if not isinstance(item, dict) or set(item) != {"key", "png"}:
            raise ValueError("Expected a render key and a PNG")
        key = item["key"]
        if (
            not isinstance(key, str)
            or not re.fullmatch(r"[a-z0-9-]+", key)
            or key in inputs
        ):
            raise ValueError("Each item needs a unique texture key")
        width, height = dimensions(key)
        data = base64.b64decode(item["png"], validate=True)
        with png(data, 4096) as image:
            if image.width * height != image.height * width:
                raise ValueError("Crop the artwork to fit its render key")
            pixels += image.width * image.height
            if pixels > 64 * 1024**2:
                raise ValueError("Split large texture edits into smaller batches")
        path = work / (key + ".png")
        path.write_bytes(data)
        inputs[key] = path
    return runtime(
        root,
        single(options, "edition"),
        inputs,
        work / "studio-project.zip",
        exact=exact == "1",
    )
