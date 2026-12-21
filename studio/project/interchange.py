"""Exchange sprite timelines and terrain with local artist tools in fresh folders."""

import argparse
import json
import os
import re
import shutil
import subprocess
import tempfile
from pathlib import Path

from PIL import Image, ImageChops

from ..styles import EDITIONS

# The source is T2 frame data, so each Aseprite cel remains independently paintable
# even when several frames share the same PNG on disk.
ASEPRITE = """
local file = assert(io.open(app.params.source, "r"))
local data = json.decode(file:read("*a"))
file:close()
local sprite = Sprite(data.width, data.height, ColorMode.RGB)
local art = sprite.layers[1]
art.name = "Artwork"
app.transaction(function()
  for i, frame in ipairs(data.frames) do
    local f = i == 1 and sprite.frames[1] or sprite:newEmptyFrame()
    -- Aseprite truncates seconds to integer milliseconds. Keep 1001 ms inside its bucket.
    f.duration = (frame.duration + 0.125) / 1000
    local img = Image{fromFile=frame.file}
    sprite:newCel(art, f, img, Point(frame.x, frame.y))
  end
  for _, tag in ipairs(data.tags) do
    local t = sprite:newTag(tag.from + 1, tag.to + 1)
    t.name = tag.name
  end
  local origin = sprite:newSlice(Rectangle(0, 0, data.width, data.height))
  origin.name = "Origin"
  origin.pivot = Point(data.origin.x, data.origin.y)
  local layer = sprite:newLayer()
  layer.name = "Ink"
  app.layer = layer
end)
sprite:saveAs(app.params.output)
"""


def tool(name):
    exe = shutil.which(os.environ.get(name.upper() + "_BIN", name))
    if not exe:
        raise FileNotFoundError(f"Install {name} or set {name.upper()}_BIN")
    return exe


def timeline(root, sheet, edition):
    if not re.fullmatch(r"[a-zA-Z0-9_-]+-s[0-9]+", sheet):
        raise ValueError(f"Invalid sheet {sheet}")
    bank, section = sheet.rsplit("-s", 1)
    prepared = root / "work/t2-prepared/sprites" / bank
    doc = json.loads((prepared / f"s{section}.json").read_bytes())
    meta = doc["meta"]
    tags = meta["frameTags"]
    origin = (
        dict(zip(("x", "y"), meta["anchor"], strict=True))
        if "anchor" in meta
        else meta["bof3"]["origin"]
    )
    rows = doc["frames"]
    size = rows[0]["sourceSize"]
    native = edition in ("native", "original")
    scale = 1 if native else 4
    if not native:
        crops = json.loads((root / "frames" / sheet / "frames.json").read_bytes())
        if len(crops["frames"]) != len(rows) or crops["scale"] != scale:
            raise ValueError("Incomplete 4× timeline")
        folder = (
            root
            / ("frames" if edition == "bicubic" else f"sprite-editions/{edition}")
            / sheet
        )
    frames = []
    for i, row in enumerate(rows):
        if native:
            path = prepared / f"s{section}_frames/{i:04}.png"
            x, y = 0, 0
        else:
            crop = crops["frames"][i]
            if not re.fullmatch(r"[0-9]+\.png", crop["file"]):
                raise ValueError("Invalid crop filename")
            path = folder / crop["file"]
            x, y = crop["offset"]
        frames.append(
            {
                "file": str(path.resolve(strict=True)),
                "x": x,
                "y": y,
                "duration": row["duration"],
            }
        )
    return {
        "width": size["w"] * scale,
        "height": size["h"] * scale,
        "origin": {k: v * scale for k, v in origin.items()},
        "frames": frames,
        "tags": tags,
    }


def check_timeline(doc, source):
    meta = doc["meta"]
    keys = ("name", "from", "to", "direction")

    def tags(rows):
        return [tuple(tag[k] for k in keys) for tag in rows]

    if tags(meta["frameTags"]) != tags(source["tags"]):
        raise ValueError("Animation tags changed")
    if [r["name"] for r in meta["layers"]] != ["Artwork", "Ink"]:
        raise ValueError("Missing authoring layers")
    if meta["slices"][0]["keys"][0]["pivot"] != source["origin"]:
        raise ValueError("Animation origin changed")
    if [r["duration"] for r in doc["frames"]] != [
        r["duration"] for r in source["frames"]
    ]:
        raise ValueError("Frame timing changed")


def check_frame(image, frame):
    x, y = frame["x"], frame["y"]
    with Image.open(frame["file"]) as raw:
        if not (
            0 <= x <= image.width - raw.width and 0 <= y <= image.height - raw.height
        ):
            raise ValueError(f"Crop exceeds canvas in {frame['file']}")
        expected = Image.new("RGBA", image.size)
        expected.paste(raw.convert("RGBA"), (x, y))
    # Fully transparent RGB values are unspecified in a flattened atlas.
    actual = image.copy()
    for pixels in (expected, actual):
        pixels.paste((0, 0, 0, 0), mask=pixels.getchannel("A").point([255] + [0] * 255))
    if ImageChops.difference(actual, expected).getbbox(alpha_only=False):
        raise ValueError(f"Round trip changed visible pixels in {frame['file']}")


def import_ase(source, output, expected=None):
    subprocess.run(
        [
            tool("aseprite"),
            "-b",
            source.resolve(),
            "--list-layers",
            "--list-tags",
            "--list-slices",
            "--format",
            "json-array",
            "--sheet-type",
            "rows",
            "--sheet-columns",
            "16",
            "--sheet",
            "sheet.png",
            "--data",
            "sheet.json",
        ],
        cwd=output,
        check=True,
    )
    doc = json.loads((output / "sheet.json").read_bytes())
    if expected:
        check_timeline(doc, expected)
    folder = output / "frames"
    folder.mkdir()
    with Image.open(output / "sheet.png") as atlas:
        for i, row in enumerate(doc["frames"]):
            rect = row["frame"]
            x, y, w, h = (rect[k] for k in ("x", "y", "w", "h"))
            frame = atlas.crop((x, y, x + w, y + h)).convert("RGBA")
            if expected:
                check_frame(frame, expected["frames"][i])
            row["file"] = f"frames/{i:04}.png"
            frame.save(output / row["file"], compress_level=2)
    (output / "frames.json").write_text(json.dumps(doc, indent=2))
    print(f"{len(doc['frames'])} frames, {len(doc['meta'].get('frameTags', []))} tags")


def export_sprite(root, sheet, edition, output):
    data = timeline(root, sheet, edition)
    project = output / "animation.aseprite"
    with tempfile.TemporaryDirectory(dir=output) as temp:
        script = Path(temp) / "build.lua"
        script.write_text(ASEPRITE)
        recipe = Path(temp) / "source.json"
        # Aseprite's newCel copies indexed PNG bytes directly into RGB sprites.
        # Expand PS1 palette colors and alpha first to avoid changing cel geometry.
        if edition in ("native", "original"):
            for i, frame in enumerate(data["frames"]):
                rgba = Path(temp) / f"{i:04}.png"
                with Image.open(frame["file"]) as raw:
                    raw.convert("RGBA").save(rgba, compress_level=1)
                frame["file"] = str(rgba.resolve())
        recipe.write_text(json.dumps(data))
        subprocess.run(
            [
                tool("aseprite"),
                "-b",
                "--script-param",
                f"source={recipe.resolve()}",
                "--script-param",
                f"output={project.resolve()}",
                "--script",
                script.resolve(),
            ],
            check=True,
        )
        import_ase(project, output, data)
    return project


BLENDER = """
import bpy, json, sys
from pathlib import Path

source, output = map(Path, sys.argv[-2:])
if source.suffix.lower() == ".blend":
    bpy.ops.wm.open_mainfile(filepath=str(source), load_ui=False, use_scripts=False)
else:
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=str(source))

def stats():
    meshes = [obj.data for obj in bpy.context.scene.objects if obj.type == "MESH"]
    return {
        "meshes": len(meshes),
        "triangles": sum(len(mesh.loop_triangles) for mesh in meshes),
        "uv_layers": sum(len(mesh.uv_layers) for mesh in meshes),
        "materials": len(bpy.data.materials),
        "images": len([image for image in bpy.data.images if image.type == "IMAGE"]),
    }

before = stats()
if not before["triangles"]:
    raise ValueError("No mesh triangles")
bpy.ops.file.pack_all()
bpy.ops.wm.save_as_mainfile(filepath=str(output / "scene.blend"))
glb = output / "scene.glb"
bpy.ops.export_scene.gltf(filepath=str(glb), export_format="GLB", export_extras=True)
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=str(glb))
after = stats()
if before["triangles"] != after["triangles"] or (before["uv_layers"] and not after["uv_layers"]):
    raise ValueError(f"Mesh round trip mismatch {before} -> {after}")
(output / "scene.json").write_text(json.dumps({"input": before, "output": after}, indent=2))
"""


def export_model(source, output):
    if source.suffix.lower() not in (".glb", ".gltf", ".blend"):
        raise ValueError("Choose a .glb, .gltf or Blender project")
    subprocess.run(
        [
            tool("blender"),
            "--background",
            "--factory-startup",
            "--disable-autoexec",
            "--python-exit-code",
            "1",
            "--python-expr",
            BLENDER,
            "--",
            source.resolve(strict=True),
            output.resolve(),
        ],
        check=True,
    )
    if not (output / "scene.json").is_file():
        raise ValueError("Blender did not finish the mesh check")
    return output / "scene.blend"


def open_artist(path, name=None):
    if name is None:
        name = (
            "blender"
            if path.suffix.lower() in (".blend", ".glb", ".gltf")
            else "aseprite"
        )
    exe = tool(name)
    if name == "blender" and path.suffix.lower() in (".glb", ".gltf"):
        subprocess.Popen(
            [
                exe,
                "--factory-startup",
                "--disable-autoexec",
                "--python-expr",
                "import bpy, sys; bpy.ops.wm.read_factory_settings(use_empty=True); bpy.ops.import_scene.gltf(filepath=sys.argv[-1])",
                "--",
                path.resolve(strict=True),
            ]
        )
    else:
        subprocess.Popen([exe, path.resolve(strict=True)])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="action", required=True)
    sprite = commands.add_parser(
        "sprite", help="Create and verify an editable Aseprite timeline"
    )
    sprite.add_argument("root", type=Path)
    sprite.add_argument("sheet", help="Studio sheet folder, e.g. bplchar_bpld012-s0")
    sprite.add_argument(
        "--edition",
        choices=sorted({"original", "native", "bicubic", *EDITIONS}),
        default="native",
    )
    read = commands.add_parser(
        "import-ase",
        help="Export edited .aseprite layers to a flattened PNG atlas and JSON",
    )
    model = commands.add_parser(
        "model",
        help="Convert .glb, .gltf or .blend to packed Blender and re-imported GLB",
    )
    launch = commands.add_parser("open", help="Open an artist file")
    launch.add_argument("--tool", choices=("aseprite", "blender", "krita"))
    for cmd in (read, model, launch):
        cmd.add_argument("source", type=Path)
    for cmd in (sprite, model, read):
        cmd.add_argument("output", type=Path, help="New output folder")
    for cmd in (sprite, model):
        cmd.add_argument(
            "--open", action="store_true", help="Launch the exported project"
        )
    args = parser.parse_args()
    if args.action == "open":
        open_artist(args.source, args.tool)
        return
    output = args.output.resolve()
    if output.exists():
        parser.error(f"Choose a fresh output folder. {output} already exists.")
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as temp:
        stage = Path(temp) / "export"
        stage.mkdir()
        if args.action == "sprite":
            project = export_sprite(args.root, args.sheet, args.edition, stage)
        elif args.action == "model":
            project = export_model(args.source, stage)
        else:
            if args.source.suffix.lower() not in (".ase", ".aseprite"):
                parser.error("Choose an Aseprite file")
            import_ase(args.source, stage)
            project = stage / "sheet.png"
        stage.rename(output)
    print(output / project.name)
    if getattr(args, "open", False):
        open_artist(output / project.name)


if __name__ == "__main__":
    main()
