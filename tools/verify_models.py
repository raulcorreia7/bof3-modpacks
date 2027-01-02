# SPDX-License-Identifier: LicenseRef-MITNC-1.0
"""Verify self-contained, triangulated terrain GLBs against Blender's MikkTSpace bake.

Pass the GLB directory after Blender's argument separator. Use -t 1 for rebakes.
"""

import argparse
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from tools.materials import read_map, validate_bindings
from tools.verify import png_size


def embedded_view(doc, binary, index):
    if index < 0:
        raise ValueError("Invalid buffer view index")
    view = doc["bufferViews"][index]
    offset, length = view.get("byteOffset", 0), view["byteLength"]
    if (
        view["buffer"] != 0
        or offset < 0
        or length <= 0
        or offset + length > len(binary) - 8
    ):
        raise ValueError("Invalid embedded buffer view")
    return view, memoryview(binary)[8 + offset : 8 + offset + length]


def check_material(doc, binary, material):
    pbr = material["pbrMetallicRoughness"]
    maps = (
        pbr["baseColorTexture"],
        material["normalTexture"],
        pbr["metallicRoughnessTexture"],
        material["emissiveTexture"],
    )
    if material["occlusionTexture"]["index"] != maps[2]["index"]:
        raise ValueError(
            "Expected packed ORM shared by occlusion and metallic/roughness"
        )
    images = [doc["textures"][info["index"]]["source"] for info in maps]
    if len(set(images)) != 4 or min(images) < 0:
        raise ValueError("Expected distinct albedo, normal, ORM and emissive maps")
    sizes = set()
    for index in images:
        image = doc["images"][index]
        _, data = embedded_view(doc, binary, image["bufferView"])
        if image["mimeType"] != "image/png":
            raise ValueError("Expected embedded PNG")
        sizes.add(png_size(bytes(data), index))
    if len(sizes) != 1:
        raise ValueError("Companion dimensions differ")


def accessor(doc, binary, index, kind):
    import numpy as np

    if index < 0:
        raise ValueError("Invalid accessor index")
    item = doc["accessors"][index]
    view, data = embedded_view(doc, binary, item["bufferView"])
    dtype = (
        {5121: "u1", 5123: "<u2", 5125: "<u4"}.get(item["componentType"])
        if kind == "SCALAR"
        else {5126: "<f4"}.get(item["componentType"])
    )
    if not dtype or item["type"] != kind or "sparse" in item:
        raise ValueError(f"Expected embedded {kind} accessor")
    width = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}[kind]
    size = np.dtype(dtype).itemsize
    stride = view.get("byteStride", width * size)
    if stride < width * size or item.get("byteOffset", 0) < 0:
        raise ValueError("Overlapping attribute stride")
    return np.ndarray(
        (item["count"], width), dtype, data, item.get("byteOffset", 0), (stride, size)
    )


def check_frame(doc, binary, primitive, *, rebake):
    import bpy
    import numpy as np

    attrs = primitive["attributes"]
    pos = accessor(doc, binary, attrs["POSITION"], "VEC3")
    normals = accessor(doc, binary, attrs["NORMAL"], "VEC3")
    uv = accessor(doc, binary, attrs["TEXCOORD_0"], "VEC2").copy()
    tangent = accessor(doc, binary, attrs["TANGENT"], "VEC4")
    indices = accessor(doc, binary, primitive["indices"], "SCALAR").ravel()
    if (
        primitive.get("mode", 4) != 4
        or not len(indices)
        or len(indices) % 3
        or indices.max() >= len(pos)
    ):
        raise ValueError("Expected indexed triangles")
    if any(
        len(a) != len(pos) or not np.isfinite(a).all()
        for a in (pos, normals, uv, tangent)
    ):
        raise ValueError("Invalid vertex attributes")
    # The Blender exporter flips V after baking tangents in the source UV frame.
    uv[:, 1] = 1 - uv[:, 1]
    t = tangent[:, :3]
    if (
        not all(
            np.allclose(np.linalg.norm(a, axis=1), 1, atol=0.001) for a in (normals, t)
        )
        or np.max(abs((normals * t).sum(axis=1))) > 0.001
        or not (abs(tangent[:, 3]) == 1).all()
    ):
        raise ValueError("Invalid orthonormal tangent frame")
    faces = indices.reshape(-1, 3)
    p, q, r = pos[faces].transpose(1, 0, 2)
    a, b, c = uv[faces].transpose(1, 0, 2)
    dp, dq = q - p, r - p
    du, dv = b - a, c - a
    # Construct the derivative cotangent frame independently of the stored tangent.
    face = np.cross(dp, dq)
    dp_dual, dq_dual = np.cross(dq, face), np.cross(face, dp)
    grad_u = dp_dual * du[:, :1] + dq_dual * dv[:, :1]
    grad_v = dp_dual * du[:, 1:] + dq_dual * dv[:, 1:]
    orientation = (np.cross(grad_u, grad_v) * face).sum(axis=1)
    if not np.isfinite(orientation).all() or np.any(orientation == 0):
        raise ValueError("Degenerate cotangent frame")
    if not np.array_equal(np.repeat(np.sign(orientation), 3), tangent[indices, 3]):
        raise ValueError("Cotangent handedness disagrees with UV winding")

    mesh = bpy.data.meshes.new("Tangent audit")
    try:
        mesh.from_pydata(pos.tolist(), [], faces.tolist())
        mesh.update()
        mesh.shade_smooth()
        mesh.normals_split_custom_set_from_vertices(normals.tolist())
        layer = mesh.uv_layers.new()
        layer.uv.foreach_set("vector", uv[indices].ravel())
        mesh.calc_tangents()
        ref = np.empty((len(indices), 3), "f")
        sign = np.empty(len(indices), "f")
        mesh.loops.foreach_get("tangent", ref.ravel())
        mesh.loops.foreach_get("bitangent_sign", sign)
        if not np.array_equal(sign, tangent[indices, 3]):
            raise ValueError("MikkTSpace handedness mismatch")
        if rebake:
            # One GLB index must never merge conflicting per-corner frames.
            tangent[indices, :3] = ref
        if not np.allclose(t[indices], ref, atol=0.001, rtol=0):
            raise ValueError("MikkTSpace mismatch on exported triangles")
        return len(pos), len(faces)
    finally:
        bpy.data.meshes.remove(mesh)


def verify_model(path, output=None):
    doc, binary = read_map(path)
    validate_bindings(doc)
    for material in doc["materials"]:
        check_material(doc, binary, material)
    if output is not None:
        binary = bytearray(binary)
    vertices = triangles = 0
    for mesh in doc["meshes"]:
        for primitive in mesh["primitives"]:
            if primitive.get("material", -1) < 0:
                raise ValueError("Missing material")
            v, f = check_frame(doc, binary, primitive, rebake=output is not None)
            vertices += v
            triangles += f
    if not triangles:
        raise ValueError("No triangles")
    if output is not None:
        # A later primitive can share vertices with an earlier one.
        for mesh in doc["meshes"]:
            for primitive in mesh["primitives"]:
                check_frame(doc, binary, primitive, rebake=False)
        # Keep the original JSON, padding, animation and embedded texture bytes.
        header = path.read_bytes()[: -len(binary)]
        with (output / path.name).open("xb") as target:
            target.write(header)
            target.write(binary)
    return vertices, triangles


def main(args):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("models", type=Path)
    parser.add_argument(
        "--rebake-dir",
        type=Path,
        help="Write copies with MikkTSpace tangents computed after triangulation",
    )
    options = parser.parse_args(args)
    files = sorted(options.models.glob("*.glb"))
    if not files:
        parser.error("No GLBs")
    if options.rebake_dir:
        import bpy

        # Parallel normal accumulation can differ in the last bits between runs.
        if bpy.context.scene.render.threads != 1:
            parser.error("Use Blender -t 1 for reproducible rebakes")
        options.rebake_dir.mkdir(parents=True, exist_ok=True)
    vertices = triangles = 0
    errors = []
    for path in files:
        try:
            v, f = verify_model(path, options.rebake_dir)
        except (ValueError, KeyError, IndexError) as error:
            errors.append(f"{path.name}: {error}")
            continue
        vertices += v
        triangles += f
    if errors:
        raise ValueError("\n".join(errors))
    print(f"Verified {len(files)} models, {vertices} vertices, {triangles} triangles")


if __name__ == "__main__":
    main(sys.argv[sys.argv.index("--") + 1 :])
