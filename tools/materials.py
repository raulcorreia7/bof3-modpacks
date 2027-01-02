# SPDX-License-Identifier: LicenseRef-MITNC-1.0
"""Read embedded terrain GLBs and validate texture coordinates and tangents."""

import json
import math
import struct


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
    """Check the shared UV layout used by terrain and relief previews."""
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
