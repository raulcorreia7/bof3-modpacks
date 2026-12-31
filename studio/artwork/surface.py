"""Compare camera normals with conservative tangent-space relief on isolated map tiles."""

import argparse
import json
import struct
import sys
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from contextlib import nullcontext
from functools import partial
from io import BytesIO
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

from ..materials import read_map

# The terrain exporter maps native 16x16 PS1 quads to 64x64 image regions.
SIZE = 64
MODEL = (
    Path.home()
    / "tools/models/comfyui/geometry_estimation/moge_2_vitl_normal_fp16.safetensors"
)


def view(doc, binary, index):
    descriptor = doc["bufferViews"][index]
    offset = 8 + descriptor.get("byteOffset", 0)
    return memoryview(binary)[offset : offset + descriptor["byteLength"]]


def quads(doc, binary, material):
    for mesh in doc["meshes"]:
        for primitive in mesh["primitives"]:
            if primitive.get("material") != material:
                continue
            accessor = doc["accessors"][primitive["attributes"]["TEXCOORD_0"]]
            index = accessor["bufferView"]
            if (
                accessor["componentType"] != 5126
                or accessor["type"] != "VEC2"
                or accessor["count"] % 4
                or doc["bufferViews"][index].get("byteStride", 8) != 8
            ):
                raise ValueError("Expected packed UV quads from terrain_export.py")
            uv = np.frombuffer(
                view(doc, binary, index),
                dtype="<f4",
                count=2 * accessor["count"],
                offset=accessor.get("byteOffset", 0),
            )
            yield from uv.reshape(-1, 4, 2)


def tiles(uvs, rgba):
    """Reject cutouts, non-tile quads and any cell reused by a different crop."""
    counts = Counter()
    blocked = set()
    height, width = rgba.shape[:2]
    for uv in uvs:
        pixels = np.rint(uv * [width, height]).astype(int)
        x, y = pixels.min(axis=0).tolist()
        u, v = pixels.max(axis=0).tolist()
        if not (0 <= x <= u < width and 0 <= y <= v < height):
            raise ValueError("Out-of-range terrain UV")
        if (
            x % SIZE == y % SIZE == 0
            and u - x == v - y == SIZE - 4
            and set(map(tuple, pixels)) == {(x, y), (u, y), (x, v), (u, v)}
        ):
            counts[x, y] += 1
        else:
            for a in range(x // SIZE, u // SIZE + 1):
                for b in range(y // SIZE, v // SIZE + 1):
                    blocked.add((a * SIZE, b * SIZE))
    for (x, y), uses in counts.most_common():
        crop = rgba[y : y + SIZE, x : x + SIZE]
        if (
            (x, y) not in blocked
            and crop.shape == (SIZE, SIZE, 4)
            and np.all(crop[:, :, 3] == 255)
        ):
            yield x, y, uses, crop[:, :, :3]


def unit(vector):
    return vector / np.maximum(np.linalg.norm(vector, axis=-1, keepdims=True), 1e-8)


def relief(rgb):
    """A stylized luminance-as-height heuristic, never a recovered physical surface."""
    colors = rgb.astype(np.float32) / 255
    linear = np.where(
        colors <= 0.04045, colors / 12.92, ((colors + 0.055) / 1.055) ** 2.4
    )
    height = linear @ np.array([0.2126, 0.7152, 0.0722], dtype=np.float32)
    dy, dx = np.gradient(height)
    # For glTF +Y up, the array row derivative runs downward. Taper at tile edges.
    edge = np.minimum(np.arange(SIZE), np.arange(SIZE)[::-1])
    weight = np.clip(np.minimum.outer(edge, edge) / 4, 0, 1)
    slope = np.stack([-dx, dy], axis=-1) * weight[:, :, None] * 3
    slope /= np.maximum(1, np.linalg.norm(slope, axis=-1, keepdims=True) / 0.28)
    return unit(np.dstack([slope, np.ones_like(height)]))


def encode(normals):
    return np.rint(np.clip(normals * 0.5 + 0.5, 0, 1) * 255).astype(np.uint8)


def append_normal(doc, payload, material, texture, normals):
    stream = BytesIO()
    Image.fromarray(normals).save(stream, format="PNG")
    png = stream.getvalue()
    payload.extend(bytes(-len(payload) % 4))
    doc["bufferViews"].append(
        {"buffer": 0, "byteOffset": len(payload), "byteLength": len(png)}
    )
    payload.extend(png)
    doc["images"].append(
        {
            "bufferView": len(doc["bufferViews"]) - 1,
            "mimeType": "image/png",
            "name": material["name"] + "-relief",
        }
    )
    doc["textures"].append(
        {"sampler": texture["sampler"], "source": len(doc["images"]) - 1}
    )
    material["normalTexture"] = {
        "index": len(doc["textures"]) - 1,
        "texCoord": 0,
        "scale": 1.0,
    }


def export(source, output, samples, selection="frequency"):
    target = output / source.name
    if target.exists() and source.samefile(target):
        raise ValueError("Choose an output directory separate from the baseline")
    doc, binary = read_map(source)
    payload = bytearray(binary[8:])
    count = 0
    candidates = []
    for i, material in enumerate(doc["materials"]):
        base = material["pbrMetallicRoughness"].get("baseColorTexture")
        if not base:
            continue
        if "normalTexture" in material or base.get("texCoord", 0) != 0:
            raise ValueError("Expected the baseline studio materials")
        texture = doc["textures"][base["index"]]
        image = doc["images"][texture["source"]]
        with Image.open(BytesIO(view(doc, binary, image["bufferView"]))) as atlas:
            rgba = np.asarray(atlas.convert("RGBA"))
        normals = np.empty_like(rgba[:, :, :3])
        normals[:] = [128, 128, 255]
        active = False
        for x, y, uses, rgb in tiles(quads(doc, binary, i), rgba):
            normal = relief(rgb)
            if np.max(np.abs(normal[:, :, :2])) < 0.01:
                continue
            normals[y : y + SIZE, x : x + SIZE] = encode(normal)
            active = True
            count += 1
            if samples:
                candidates.append((uses, f"{source.stem}-m{i}-{x}-{y}", rgb.copy()))
        if active:
            append_normal(doc, payload, material, texture, normals)
    payload.extend(bytes(-len(payload) % 4))
    doc["buffers"][0]["byteLength"] = len(payload)
    metadata = json.dumps(doc, separators=(",", ":")).encode()
    metadata += b" " * (-len(metadata) % 4)
    header = struct.pack(
        "<4sIII4s",
        b"glTF",
        2,
        28 + len(metadata) + len(payload),
        len(metadata),
        b"JSON",
    )
    target.write_bytes(
        header + metadata + struct.pack("<I4s", len(payload), b"BIN\0") + payload
    )
    checked, updated = read_map(target)
    if checked != doc or updated[8 : len(binary)] != binary[8:]:
        raise ValueError(f"Geometry or base texture bytes changed in {target}")
    if selection == "color-spread":
        candidates.sort(key=lambda item: -item[2].std())
    else:
        candidates.sort(key=lambda item: -item[0])
    return count, candidates[:samples]


def cpu_model(comfy, weights):
    sys.path.insert(0, str(comfy.resolve()))
    argv = sys.argv
    try:
        sys.argv = [argv[0], "--cpu"]
        import comfy.options

        comfy.options.enable_args_parsing()
        import torch
        from comfy.ldm.moge.model import MoGeModel
        from comfy.utils import load_torch_file
    finally:
        sys.argv = argv
    torch.set_num_threads(4)
    model = MoGeModel(load_torch_file(str(weights), safe_load=True))
    if model.load_device.type != "cpu":
        raise RuntimeError("Run as a standalone CPU process")

    @torch.inference_mode()
    def predict(rgb):
        source = torch.from_numpy(rgb.copy()).permute(2, 0, 1).float() / 255
        prediction = model.infer(
            source[None],
            resolution_level=0,
            force_projection=False,
            fov_x=60,
            apply_mask=False,
        )
        # Match ComfyUI's normal_opengl visualization, not a tangent-space conversion.
        normal = prediction["normal"][0].cpu().numpy() * [1, -1, -1]
        if not np.isfinite(normal).all():
            raise ValueError("Non-finite camera normals")
        return unit(normal)

    return predict


def angle(normals, other):
    cosine = np.sum(normals * other, axis=-1)
    return float(np.degrees(np.arccos(cosine.clip(-1, 1))).mean())


def stats(rgb, predict):
    first = predict(rgb)
    rotated = predict(rgb[::-1, ::-1])[::-1, ::-1] * [-1, -1, 1]
    return first, {
        "mean_tilt": round(angle(first, [0, 0, 1]), 2),
        "rotation_error": round(angle(first, rotated), 2),
    }


def shade(rgb, normal):
    # Fixed directional diffuse preview. No light is written back into the GLB.
    dot = normal @ unit(np.array([-0.65, 0.4, 0.65]))
    gain = (0.25 + np.maximum(0, dot)) / (
        0.25 + 0.65 / np.linalg.norm([-0.65, 0.4, 0.65])
    )
    return np.rint(np.clip(rgb * gain[:, :, None] ** (1 / 2.2), 0, 255)).astype(
        np.uint8
    )


def compare(output, samples, predict):
    tests = [(0, "flat-control", np.full((SIZE, SIZE, 3), 128, np.uint8)), *samples]
    headings = [
        "Flat baseline",
        "Camera normals",
        "Camera relit",
        "Local relief",
        "Relief relit",
    ]
    sheet = Image.new("RGB", (820, 40 + len(tests) * 186), "#12181e")
    text = ImageDraw.Draw(sheet)
    for i, heading in enumerate(headings):
        text.text((10 + 162 * i, 10), heading, fill="#f7d398")
    records = []
    for i, (uses, name, rgb) in enumerate(tests):
        model, mstats = stats(rgb, predict)
        local, lstats = stats(rgb, relief)
        row = {"tile": name, "quads": uses, "camera": mstats, "relief": lstats}
        print(row, flush=True)
        records.append(row)
        y = 36 + i * 186
        text.text(
            (10, y),
            f"{name}   |   180° consistency error   {mstats['rotation_error']:.1f}° camera   "
            f"{lstats['rotation_error']:.1f}° relief",
            fill="#b5ecda",
        )
        for j, crop in enumerate(
            [rgb, encode(model), shade(rgb, model), encode(local), shade(rgb, local)]
        ):
            sheet.paste(
                Image.fromarray(crop).resize((156, 156), Image.Resampling.NEAREST),
                (10 + 162 * j, y + 19),
            )
    sheet.save(output / "comparison.png")
    (output / "scores.json").write_text(json.dumps(records, indent=2))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("areas", type=int, nargs="*")
    parser.add_argument(
        "--all", action="store_true", help="Export all available PBR maps"
    )
    parser.add_argument("--materials", type=Path, help="Override the PBR input folder")
    parser.add_argument("--jobs", type=int, choices=range(1, 7), default=1)
    parser.add_argument(
        "--probe",
        type=int,
        default=0,
        help="Probe MoGe on N isolated tiles per area (CPU only)",
    )
    parser.add_argument(
        "--selection",
        choices=("frequency", "color-spread"),
        default="frequency",
        help="Rank candidate tiles by draw count or standard deviation across RGB values.",
    )
    parser.add_argument(
        "--comfy", type=Path, default=Path.home() / "tools/state/remaster/ComfyUI"
    )
    parser.add_argument("--model", type=Path, default=MODEL)
    args = parser.parse_args()
    if args.probe < 0 or any(not 0 <= a < 200 for a in args.areas):
        parser.error("Use a nonnegative sample count and area IDs between 0 and 199")
    if args.all == bool(args.areas):
        parser.error("Choose --all or one or more area IDs")
    materials = args.materials or args.root / "materials"
    sources = (
        sorted(materials.glob("area[0-9][0-9][0-9].glb"))
        if args.all
        else [materials / f"area{area:03}.glb" for area in dict.fromkeys(args.areas)]
    )
    if not sources or not all(
        path.is_file() and not path.is_symlink() for path in sources
    ):
        parser.error(f"Expected local PBR maps in {materials}")
    args.output.mkdir(parents=True, exist_ok=True)
    samples = []
    work = partial(
        export, output=args.output, samples=args.probe, selection=args.selection
    )
    jobs = min(args.jobs, len(sources))
    with ProcessPoolExecutor(jobs) if jobs > 1 else nullcontext() as pool:
        results = pool.map(work, sources) if pool else map(work, sources)
        for path, (total, chosen) in zip(sources, results, strict=True):
            print(path.name, total, "isolated tiles", flush=True)
            samples.extend(chosen)
    if args.probe:
        compare(args.output, samples, cpu_model(args.comfy, args.model))


if __name__ == "__main__":
    main()
