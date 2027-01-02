# SPDX-License-Identifier: LicenseRef-MITNC-1.0
"""Validate PNG chunks before packing textures or inspecting embedded maps."""

import struct
import zlib

PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"


def png_size(data: bytes, name: object) -> tuple[int, int]:
    if not data.startswith(PNG_SIGNATURE + b"\x00\x00\x00\rIHDR"):
        raise ValueError(f"{name}: not a PNG")
    offset = len(PNG_SIGNATURE)
    has_pixels = False
    while offset + 12 <= len(data):
        size, kind = struct.unpack_from(">I4s", data, offset)
        end = offset + 8 + size
        if end + 4 > len(data):
            break
        checksum = struct.unpack_from(">I", data, end)[0]
        if zlib.crc32(memoryview(data)[offset + 4 : end]) != checksum:
            raise ValueError(f"Invalid PNG checksum in {name}")
        offset = end + 4
        if kind == b"IDAT" and size:
            has_pixels = True
        if kind == b"IEND":
            if size or not has_pixels or offset != len(data):
                raise ValueError(f"Invalid PNG end in {name}")
            return struct.unpack_from(">II", data, 16)
    raise ValueError(f"Truncated PNG {name}")
