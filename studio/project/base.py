"""Build the first Faithful texture edition from prepared disc assets and Enhanced."""

import argparse
import json
import os
import re
import shutil
import struct
import subprocess
import tempfile
from collections import defaultdict
from io import BytesIO
from pathlib import Path

import numpy as np
from PIL import Image

from capture_faithful import JOURNEY, ROUTES
from capture_fields import CONTROL, MANIFEST
from faithful import catalog, collect, pack_group, package
from pack_writer import write_pack
from terrain_faithful import layer
from texture_pack import padded_rgb

from .. import build, paths
from ..artwork import palettes
from ..artwork.surface import quads, view
from ..materials import read_map
from ..processing.networks import MAX_BATCH, FaithfulWorld
from ..processing.treatment import faithful, portable_bicubic
from ..rendering import routes
from ..textures import index_packs
from .seed import seed


def retain(folder, group, captures, seen):
    """Keep the first authentic draw of each key, including its palette metadata."""
    for path in folder.glob("*.bin"):
        if path.stem in seen:
            continue
        dest = captures / group
        dest.mkdir(exist_ok=True)
        path.rename(dest / path.name)
        sidecar = path.with_suffix(".json")
        sidecar.rename(dest / sidecar.name)
        seen.add(path.stem)


def replay(
    binary,
    disc,
    work,
    script,
    frames,
    flags,
    *,
    camp=None,
    field=None,
    settings=(),
    mods=(),
):
    saves = work / "saves"
    if camp:
        shutil.copytree(camp, saves)
    else:
        saves.mkdir()
    mod_dir = work / "mods"
    mod_dir.mkdir()
    options = []
    if field:
        values = ",".join(f"{{{a},{x},{y}}}" for a, x, y in field["steps"])
        write_pack(
            mod_dir / "fieldscan.pk4",
            {
                "mod.toml": MANIFEST,
                "scripts/control.luau": (CONTROL % ("{" + values + "}")).encode(),
            },
        )
        options = ["--mod", "fieldscan"]
    for path in mods:
        if path.suffix != ".pk4" or (mod_dir / path.name).exists():
            raise ValueError(f"Expected a distinct PK4 for replay, got {path.name}")
        shutil.copyfile(path, mod_dir / path.name)
        options.extend(("--mod", path.stem))
    source = work / "input.txt"
    source.write_text(script)
    log = work / "log"
    dumps = work / "textures"
    cmd = [
        binary,
        "--headless",
        "--internal-res",
        "2",
        "--set",
        "video.texture_scale=4x",
        "--set",
        "video.texture_policy=all",
        *(arg for value in settings for arg in ("--set", value)),
        "--mods-dir",
        mod_dir,
        *options,
        "--out",
        log,
        "--dump-textures",
        dumps,
        "--input",
        source,
        "--frames",
        str(frames),
        *(f"--{flag}" for flag in sorted(flags)),
        disc,
    ]
    env = dict(
        os.environ,
        XDG_CONFIG_HOME=str(work),
        XDG_CACHE_HOME=str(work),
        BOF3_SAVE_DIR=str(saves),
        SDL_VIDEO_DRIVER="offscreen",
        SDL_AUDIO_DRIVER="dummy",
    )
    subprocess.run(cmd, check=True, env=env, cwd=work, timeout=600)
    report = json.loads((log / "report.json").read_bytes())
    if report["reason"] != "frames reached" or not any(dumps.glob("*.bin")):
        raise RuntimeError(f"Incomplete Enhanced capture at {frames} frames")
    if field:
        loaded = {
            int(match[1])
            for row in report["images"]
            if row["vblank"] > 2200
            and (match := re.search(r"world\d+/area(\d+)", row["image"]))
        }
        if sorted(loaded) != field["loaded"]:
            raise RuntimeError(
                f"Expected areas {field['loaded']}, got {sorted(loaded)}"
            )
    return dumps


def capture_routes(binary, disc, captures, seen, mode):
    tool = routes._route_tool(paths.enhanced_root())

    def route(name):
        return tool["load"](tool["ROUTES_DIR"] / f"{name}.txt")

    camp = captures.parent / "camp"
    for group, name, frames in ROUTES:
        print(f"Capture {name} to frame {frames}", flush=True)
        script = route(name)
        saved = name.startswith("h3-")
        flags = set(script.requires)
        if saved:
            flags.add("fast-cd-load")
        with tempfile.TemporaryDirectory(dir=captures.parent) as temp:
            work = Path(temp)
            dumps = replay(
                binary,
                disc,
                work,
                script.flat,
                frames,
                flags,
                camp=camp if saved else None,
            )
            retain(dumps, group, captures, seen)
            if name == "save-and-load":
                if not (work / "saves/card1.mcr").is_file():
                    raise RuntimeError("The save route did not create its camp card")
                (work / "saves").rename(camp)
        if mode == "title" or (
            mode == "story" and name == JOURNEY and group == "battle"
        ):
            return

    prefix, movement, _ = route("h3-start").flat.partition("hold down left")
    if not movement:
        raise ValueError("Camp route has changed")
    fields = json.loads((paths.MODS_DIR / "field_routes.json").read_bytes())
    for name, spec in fields.items():
        print(f"Capture field route {name}", flush=True)
        with tempfile.TemporaryDirectory(dir=captures.parent) as temp:
            dumps = replay(
                binary,
                disc,
                Path(temp),
                prefix,
                2600 + 420 * len(spec["steps"]),
                {"fast-cd-load"},
                camp=camp,
                field=spec,
            )
            retain(dumps, spec["group"], captures, seen)


def map_uploads(catalog):
    result = defaultdict(dict)
    for row in palettes.sources(catalog):
        if (row["type"], row["load_arg"]) in (
            ("texture", "0x0a081000"),
            ("palette", "0x80033e00"),
        ) and row["source"].startswith("BIN/WORLD"):
            name = palettes.palette_id(row).split("_slot")[0]
            if row["type"] in result[name]:
                raise ValueError(f"Ambiguous terrain upload in {name}")
            result[name][row["type"]] = row
    if not result:
        raise ValueError("No terrain uploads found in T1 catalog")
    return result


def lit_quads(doc, binary, material):
    """A disc draw with zero vertex shade cannot identify a visible terrain tile."""
    for mesh in doc["meshes"]:
        for primitive in mesh["primitives"]:
            if primitive.get("material") != material:
                continue
            colors = doc["accessors"][primitive["attributes"]["COLOR_0"]]
            if colors["componentType"] != 5126 or colors["type"] != "VEC4":
                raise ValueError("Expected float RGBA vertex colors")
            values = np.frombuffer(
                view(doc, binary, colors["bufferView"]),
                dtype="<f4",
                count=colors["count"] * 4,
                offset=colors.get("byteOffset", 0),
            )
            yield from values.reshape(-1, 4, 4)[:, :, :3].any(axis=(1, 2))


def map_rectangles(doc, binary):
    """Expand inclusive PS1 texel coordinates to half-open crop bounds."""
    by_image = defaultdict(set)
    for i, material in enumerate(doc["materials"]):
        binding = material["pbrMetallicRoughness"].get("baseColorTexture")
        if not binding:
            continue
        image = doc["textures"][binding["index"]]["source"]
        for quad, lit in zip(
            quads(doc, binary, i), lit_quads(doc, binary, i), strict=True
        ):
            if not lit:
                continue
            uv = np.rint(quad * 256).astype(int)
            u, v = uv.min(axis=0)
            r, b = uv.max(axis=0) + 1
            if u < 0 or v < 0 or r > 256 or b > 256:
                raise ValueError("Terrain UV outside 256×256 page")
            by_image[image].add((u, v, r, b))
    return by_image


def write_map(target, doc, geometry, payload):
    payload.extend(bytes(-len(payload) % 4))
    doc["buffers"][0]["byteLength"] = len(payload)
    doc["asset"]["extras"]["bof3"]["texture_scale"] = 4
    meta = json.dumps(doc, separators=(",", ":")).encode()
    meta += b" " * (-len(meta) % 4)
    header = struct.pack(
        "<4sIII4s", b"glTF", 2, 28 + len(meta) + len(payload), len(meta), b"JSON"
    )
    target.write_bytes(
        header + meta + struct.pack("<I4s", len(payload), b"BIN\0") + payload
    )
    checked, binary = read_map(target)
    if checked != doc or binary[8 : 8 + len(geometry)] != geometry:
        raise ValueError(f"Map geometry changed in {target}")


def map_area(mesh, sheet, colors, output, dumps):
    doc, binary = read_map(mesh)
    info = doc["asset"]["extras"]["bof3"]
    geometry = binary[8 : 8 + info["geometry_bytes"]]
    payload = bytearray(geometry)
    rectangles = map_rectangles(doc, binary)
    keys = set()
    output.mkdir()
    for i, image in enumerate(doc["images"]):
        binding = image["extras"]["bof3"]
        page, clut = binding["page"], binding["clut"]
        if rectangles[i]:
            pixels, ids = layer(dumps, sheet, colors, page, clut, rectangles[i])
            keys.update(ids)
            native = Image.fromarray(pixels)
        else:
            # A fully shaded surface still needs its alpha cutout in the GLB.
            with Image.open(BytesIO(view(doc, binary, image["bufferView"]))) as atlas:
                native = atlas.convert("RGBA")
        png = output / f"page-{page[0]}-clut-{clut[1]}.png"
        scaled = faithful(native)
        scaled.putalpha(
            native.getchannel("A").resize(scaled.size, Image.Resampling.NEAREST)
        )
        scaled.save(png, compress_level=3)
        data = png.read_bytes()
        payload.extend(bytes(-len(payload) % 4))
        doc["bufferViews"][image["bufferView"]].update(
            byteOffset=len(payload), byteLength=len(data)
        )
        payload.extend(data)
    write_map(output / f"{output.name}.glb", doc, geometry, payload)
    return (
        {
            "area": output.name,
            "quads": info["quad_count"],
            "layers": len(doc["images"]),
        },
        keys,
    )


def map_data(source, entries):
    """Read verified area uploads in native PS1 page and palette order."""
    sheet = np.frombuffer(palettes.raw_bytes(source, entries["texture"]), np.uint8)
    sheet = sheet.reshape(8, 16, 32, 64).transpose(0, 2, 1, 3).reshape(256, 1024)
    colors = np.frombuffer(
        palettes.raw_bytes(source, entries["palette"]), "<u2"
    ).reshape(-1, 256)
    return sheet, colors


def terrain(root, captures, seen, selected):
    source = root / "work/t1-extracted/catalog"
    meshes = root / "work/t2-prepared/meshes"
    maps = captures.parent / "maps"
    maps.mkdir()
    rows = []
    uploads = map_uploads(source)
    missing = selected - {name.split("_")[-1] for name in uploads}
    if missing:
        raise ValueError(f"No terrain uploads for {sorted(missing)}")
    for name, entries in sorted(uploads.items()):
        area = name.split("_")[-1]
        if selected and area not in selected:
            continue
        sheet, colors = map_data(source, entries)
        with tempfile.TemporaryDirectory(dir=maps) as temp:
            row, keys = map_area(
                meshes / f"{name}.glb", sheet, colors, maps / area, Path(temp)
            )
            retain(Path(temp), f"terrain-{area[4:6]}0", captures, seen)
        print(f"{area}: {len(keys)} terrain candidates", flush=True)
        rows.append((row, keys))
    return rows


def render_group(files, group, folder, model):
    interface = group in build.INTERFACE
    transform = portable_bicubic if interface else faithful
    batched = model is not None and not interface
    # CPU transforms have no batching gain. Write each 4× page before loading the next.
    count = MAX_BATCH if batched else 1
    for start in range(0, len(files), count):
        inputs = {}
        for path in files[start : start + count]:
            width, height, rgb = padded_rgb(path)
            inputs[path.stem] = Image.frombytes("RGB", (width, height), rgb)
        if batched:
            outputs = model.render(inputs, group, False)
        else:
            outputs = {key: transform(image) for key, image in inputs.items()}
        for key in inputs:
            target = folder / f"{key}.png"
            outputs.pop(key).save(target, compress_level=4)
            yield target


def make_packs(release, captures, areas, *, model=None):
    packs = release / "editions/faithful/packs"
    packs.mkdir(parents=True)
    for label, quality in build.PROFILES.items():
        package(packs, label, {"profile.toml": build.profile(quality)})
    sources = collect((path.name, path) for path in sorted(captures.iterdir()))
    if not sources:
        raise ValueError("No textures to package")
    groups = defaultdict(list)
    for group, path in sources.values():
        groups[group].append(path)
    for group, files in groups.items():
        with tempfile.TemporaryDirectory(dir=release) as folder:
            images = list(render_group(files, group, Path(folder), model))
            pack_group(packs, group, images)
    catalog(packs)
    index = {
        k: path.relative_to(release).as_posix() for k, (_, path) in sources.items()
    }
    (release / "sources.json").write_text(json.dumps(index))
    if areas:
        ownership = index_packs(packs)
        rows = [
            dict(row, packs=sorted({ownership[k].name for k in keys}))
            for row, keys in areas
        ]
        (release / "maps/index.json").write_text(json.dumps(rows))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--disc", type=Path)
    parser.add_argument(
        "--faithful-model",
        action="store_true",
        help="Use local Anime 6B for bounded world detail in the initial capture packs",
    )
    parser.add_argument("--binary", type=Path, default=paths.binary())
    parser.add_argument(
        "--routes",
        choices=("full", "story", "title", "none"),
        default="full",
        help="Full story, camp and field routes by default. Choose story to stop at the first road battle, title for one boot or none to skip Enhanced.",
    )
    choice = parser.add_mutually_exclusive_group()
    choice.add_argument(
        "--area",
        action="append",
        default=[],
        help="Bake only this map, e.g. area024. Repeat to combine maps.",
    )
    choice.add_argument(
        "--no-terrain", action="store_true", help="Package only observed Enhanced draws"
    )
    args = parser.parse_args()
    root = args.root.resolve()
    if args.routes == "none" and args.no_terrain:
        parser.error("Choose terrain or a capture route")
    for name in (
        "sources.json",
        "originals",
        "editions/faithful",
        "maps",
        "work/render",
    ):
        if (root / name).exists():
            parser.error(f"Choose a fresh workspace without {root / name}")
    if not args.no_terrain:
        for required in ("t1-extracted/catalog/assets.jsonl", "t2-prepared/meshes"):
            if not (root / "work" / required).exists():
                parser.error(f"Run extract and prepare first. Missing work/{required}")
        for area in args.area:
            if not re.fullmatch(r"area[0-9]{3}", area):
                parser.error(f"Expected an area ID such as area024, got {area}")
    root.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory(dir=root.parent) as temp:
        release = Path(temp)
        captures = release / "captures"
        captures.mkdir()
        seen = set()
        if args.routes != "none":
            disc = paths.require_disc(parser, args.disc)
            capture_routes(
                args.binary.resolve(), disc.resolve(), captures, seen, args.routes
            )
        print(f"{len(seen)} observed Enhanced draws", flush=True)
        areas = [] if args.no_terrain else terrain(root, captures, seen, set(args.area))
        model = FaithfulWorld() if args.faithful_model else None
        make_packs(release, captures, areas, model=model)
        seed(release, root)


if __name__ == "__main__":
    main()
