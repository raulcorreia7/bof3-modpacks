"""Export editable glTF terrain variants for offline lighting previews."""

import argparse
import json
import math
import struct
from pathlib import Path


def read_map(path):
    data = path.read_bytes()
    magic, version, size, length, kind = struct.unpack_from("<4sIII4s", data)
    if (magic, version, size, kind) != (b"glTF", 2, len(data), b"JSON"):
        raise ValueError(f"Expected a glTF 2.0 binary map in {path}")
    end = 20 + length
    doc = json.loads(data[20:end])
    binary = data[end:]
    if struct.unpack_from("<I4s", binary) != (len(binary) - 8, b"BIN\0"):
        raise ValueError(f"Missing embedded map data in {path}")
    return doc, binary


def validate_bindings(doc):
    """Check the shared UV layout used by Studio terrain and relief previews."""
    for mesh in doc["meshes"]:
        for primitive in mesh["primitives"]:
            if "material" not in primitive:
                continue
            material = doc["materials"][primitive["material"]]
            validate_surface(doc, primitive["attributes"], material)


def validate_surface(doc, attributes, material):
    pbr = material["pbrMetallicRoughness"]
    bindings = (
        pbr.get("baseColorTexture"),
        pbr.get("metallicRoughnessTexture"),
        material.get("occlusionTexture"),
        material.get("normalTexture"),
        material.get("emissiveTexture"),
    )
    for binding in bindings:
        if binding is None:
            continue
        if binding.get("texCoord", 0) != 0 or "TEXCOORD_0" not in attributes:
            raise ValueError("Expected shared TEXCOORD_0 for terrain textures")
        if not 0 <= binding["index"] < len(doc["textures"]):
            raise ValueError("Invalid terrain texture index")
    scale = material.get("normalTexture", {}).get("scale", 1.0)
    if not math.isfinite(scale) or scale < 0:
        raise ValueError("Invalid normal scale")
    if "TANGENT" in attributes:
        tangent = doc["accessors"][attributes["TANGENT"]]
        if tangent["type"] != "VEC4" or tangent["componentType"] != 5126:
            raise ValueError("Expected floating-point VEC4 tangents with handedness")


def export(source, target, roughness, specular):
    doc, binary = read_map(source)
    validate_bindings(doc)
    # The maps already contain baked surface shading. Keep the texture, vertex
    # colors and cutouts intact and control only the response to studio lights.
    for material in doc["materials"]:
        surface = material["pbrMetallicRoughness"]
        if "baseColorTexture" in surface:
            metadata = material.setdefault("extras", {}).setdefault("bof3", {})
            metadata.update(
                uv_set=0,
                tangent_basis="uv",
                lighting="ground",
                shadow_caster=material.get("alphaMode") != "BLEND",
            )
        surface["metallicFactor"] = 0.0
        surface["roughnessFactor"] = roughness
        extensions = material.setdefault("extensions", {})
        extensions["KHR_materials_specular"] = {"specularFactor": specular}
    used = doc.setdefault("extensionsUsed", [])
    if "KHR_materials_specular" not in used:
        used.append("KHR_materials_specular")

    payload = json.dumps(doc, separators=(",", ":")).encode()
    payload += b" " * (-len(payload) % 4)
    header = struct.pack(
        "<4sIII4s", b"glTF", 2, 20 + len(payload) + len(binary), len(payload), b"JSON"
    )
    target.write_bytes(header + payload + binary)
    if read_map(target) != (doc, binary):
        raise ValueError(f"Round trip failed for {target}")
    return len(doc["materials"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--roughness", type=float, default=0.88)
    parser.add_argument("--specular", type=float, default=0.25)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    if not (0 <= args.roughness <= 1 and 0 <= args.specular <= 1):
        parser.error("Roughness and specular must both be in [0, 1]")
    maps = args.root / "maps"
    sources = sorted(maps.glob("area[0-9][0-9][0-9]/area[0-9][0-9][0-9].glb"))
    if not sources or any(path.parent.name != path.stem for path in sources):
        parser.error(f"Expected maps grouped by area in {maps}")
    output = args.output or args.root / "materials"
    output.mkdir(parents=True)
    total = sum(
        export(path, output / path.name, args.roughness, args.specular)
        for path in sources
    )
    print(f"Exported {len(sources)} maps and {total} preview materials to {output}")


if __name__ == "__main__":
    main()
