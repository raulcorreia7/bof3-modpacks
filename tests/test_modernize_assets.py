"""Unit tests for tools/modernize_assets.py companion PBR generation and deduplication."""

from __future__ import annotations

import struct
import sys
import tempfile
import tomllib
import unittest
import zipfile
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from tools.modernize_assets import (
    classify_material,
    encode_png_pure,
    generate_pbr_maps,
    modernize_directory,
    read_png_pure,
)


def _filtered_png(width: int, height: int, rgba: bytes, filt_type: int) -> bytes:
    """Build a valid PNG using a specific row filter (0..4) to verify decoder parity."""
    stride = width * 4
    raw = bytearray()
    prev = bytearray(stride)
    for y in range(height):
        row = bytearray(rgba[y * stride : (y + 1) * stride])
        raw.append(filt_type)
        for i in range(stride):
            a = row[i - 4] if i >= 4 else 0
            b = prev[i]
            c = prev[i - 4] if i >= 4 else 0
            if filt_type == 0:
                pred = 0
            elif filt_type == 1:
                pred = a
            elif filt_type == 2:
                pred = b
            elif filt_type == 3:
                pred = (a + b) >> 1
            else:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pred = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
            raw.append((row[i] - pred) & 0xFF)
        prev = row

    def chunk(ctype: bytes, payload: bytes) -> bytes:
        crc = zlib.crc32(payload, zlib.crc32(ctype)) & 0xFFFFFFFF
        return (
            struct.pack(">I", len(payload)) + ctype + payload + struct.pack(">I", crc)
        )

    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", zlib.compress(bytes(raw), level=6))
        + chunk(b"IEND", b"")
    )


def _solid_rgba(width: int, height: int, r: int, g: int, b: int, a: int = 255) -> bytes:
    return bytes([r, g, b, a]) * (width * height)


class ModernizeAssetsTests(unittest.TestCase):
    def test_pure_python_png_roundtrip_all_filters(self) -> None:
        width, height = 6, 4
        pixels = bytearray()
        for y in range(height):
            for x in range(width):
                pixels.extend(
                    ((x * 40) & 0xFF, (y * 60) & 0xFF, ((x + y) * 30) & 0xFF, 255)
                )
        with tempfile.TemporaryDirectory() as folder:
            for filt in range(5):
                path = Path(folder) / f"filt_{filt}.png"
                path.write_bytes(_filtered_png(width, height, bytes(pixels), filt))
                w, h, decoded = read_png_pure(path)
                self.assertEqual((w, h), (width, height))
                self.assertEqual(bytes(decoded), bytes(pixels))

    def test_normal_map_flat_and_edge(self) -> None:
        flat = _solid_rgba(8, 8, 128, 128, 128)
        normal, _, _ = generate_pbr_maps(8, 8, flat, material_class="stone")
        self.assertEqual(tuple(normal[:3]), (128, 128, 255))

        step = bytearray()
        for _y in range(8):
            for x in range(8):
                val = 20 if x < 4 else 240
                step.extend((val, val, val, 255))
        edge_normal, _, _ = generate_pbr_maps(8, 8, step, material_class="stone")
        center = (4 * 8 + 4) * 3
        self.assertNotEqual(edge_normal[center], 128)
        self.assertGreater(edge_normal[center + 2], 128)

    def test_material_classification_and_orm(self) -> None:
        metal_px = _solid_rgba(8, 8, 190, 192, 198)
        stone_px = _solid_rgba(8, 8, 95, 92, 88)
        self.assertEqual(classify_material("sword_metal.png", metal_px), "metal")
        self.assertEqual(classify_material("stone_wall.png", stone_px), "stone")
        self.assertEqual(classify_material("forest_leaf.png", stone_px), "foliage")
        _, metal_orm, _ = generate_pbr_maps(8, 8, metal_px, material_class="metal")
        _, stone_orm, _ = generate_pbr_maps(8, 8, stone_px, material_class="stone")
        self.assertGreater(metal_orm[2], stone_orm[2])  # metallic channel
        self.assertLess(metal_orm[1], stone_orm[1])  # smoother roughness

        crystal_px = _solid_rgba(8, 8, 120, 110, 235)
        _, crystal_orm, crystal_emit = generate_pbr_maps(
            8, 8, crystal_px, material_class="crystal"
        )
        self.assertEqual(crystal_orm[2], 0)  # pure dielectric
        self.assertFalse(any(crystal_emit))  # passive mineral emits zero

    def test_emissive_chroma_and_alpha_gate(self) -> None:
        px = bytearray()
        px.extend((255, 160, 10, 255))  # bright saturated orange -> emits
        px.extend((250, 250, 250, 255))  # bright neutral white -> blocked
        px.extend((25, 25, 25, 255))  # dark neutral -> blocked
        px.extend((255, 160, 10, 0))  # transparent -> blocked
        _, _, emissive = generate_pbr_maps(4, 1, px, material_class="emissive")
        self.assertGreater(emissive[0], 0)
        self.assertEqual(tuple(emissive[3:6]), (0, 0, 0))
        self.assertEqual(tuple(emissive[6:9]), (0, 0, 0))
        self.assertEqual(tuple(emissive[9:12]), (0, 0, 0))

    def test_deduplication_schema1_and_deterministic_pk4(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            src = root / "src"
            src.mkdir()
            png_bytes = encode_png_pure(
                4, 4, _solid_rgba(4, 4, 255, 140, 20), rgba=True
            )
            (src / "lantern_a.png").write_bytes(png_bytes)
            (src / "lantern_b.png").write_bytes(png_bytes)

            pk4_a = root / "a.pk4"
            pk4_b = root / "b.pk4"
            res_a = modernize_directory(
                src, root / "out_a", pack_id="test-pbr", pk4_out=pk4_a, pure_python=True
            )
            res_b = modernize_directory(
                src, root / "out_b", pack_id="test-pbr", pk4_out=pk4_b, pure_python=True
            )
            self.assertEqual(len(res_a), 1)
            self.assertEqual(res_a, res_b)
            self.assertEqual(pk4_a.read_bytes(), pk4_b.read_bytes())

            pack_meta = tomllib.loads((root / "out_a" / "pack.toml").read_text("utf-8"))
            mat_meta = tomllib.loads(
                (root / "out_a" / "materials.toml").read_text("utf-8")
            )
            self.assertEqual(pack_meta["schema"], 1)
            self.assertIs(pack_meta["textures"], True)
            self.assertEqual(pack_meta["source_files"], 2)
            self.assertEqual(pack_meta["unique_assets"], 1)
            self.assertEqual(pack_meta["deduplicated_duplicates"], 1)
            self.assertEqual(mat_meta["schema"], 1)
            self.assertEqual(mat_meta["materials"][0]["class"], "emissive")

            with zipfile.ZipFile(pk4_a) as zf:
                names = set(zf.namelist())
                self.assertIn("mod.toml", names)
                self.assertIn("pack.toml", names)
                self.assertIn("materials.toml", names)
                self.assertIn(res_a[0].normal_path, names)
                self.assertIn(res_a[0].orm_path, names)
                self.assertIn(res_a[0].emissive_path, names)

    def test_class_coverage_and_runtime_bindings(self):
        mapping = tomllib.loads((ROOT / "packs/brightmaps/mapping.toml").read_text())
        layout = mapping["companions"]["enhanced"]
        expected = {
            "lights": ("emitter", "quad", False),
            "sprites": ("actor", "billboard", True),
            "effects": ("emissive", "quad", False),
            "terrain": ("ground", "uv", True),
            "models": ("raised", "mesh", True),
            "ui": ("unlit", "none", False),
        }
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        src, out, pack = root / "src", root / "out", root / "demo.zip"
        pixels = _solid_rgba(4, 2, 0, 0, 0, 0) + _solid_rgba(4, 2, 0, 255, 255)
        png = encode_png_pure(4, 4, pixels, rgba=True)
        for i, role in enumerate(expected):
            folder = src / role
            folder.mkdir(parents=True)
            prefix = "tex-" if role == "terrain" else ""
            (folder / f"{prefix}1x1-{i:016x}.png").write_bytes(png)
        (src / "ignored_orm.png").write_bytes(png)
        options = {"normal_strength": 0.375, "pk4_out": pack}
        generated = modernize_directory(src, out, **options)
        self.assertEqual(
            generated,
            modernize_directory(src, out, check=True, pure_python=True, **options),
        )
        self.assertEqual(len(generated), len(expected))
        with zipfile.ZipFile(pack) as archive:
            manifest = tomllib.loads(archive.read("pack.toml").decode())
            meta = tomllib.loads(archive.read("materials.toml").decode())
            self.assertEqual(meta["albedo_color_space"], "srgb")
            self.assertEqual(meta["normal_space"], "tangent")
            self.assertEqual(meta["normal_convention"], "OpenGL +Y")
            self.assertEqual(
                meta["orm_channels"], ["occlusion", "roughness", "metallic"]
            )
            for channel in ("normal", "orm", "emissive"):
                self.assertEqual(meta[channel + "_color_space"], "linear")
            self.assertCountEqual(
                [row["asset_class"] for row in meta["materials"]], expected.keys()
            )
            for asset, mat in zip(manifest["assets"], meta["materials"], strict=True):
                key, role = asset["key"], asset["asset_class"]
                self.assertEqual(Path(asset["sources"][0]).stem, key)
                self.assertEqual((mat["key"], mat["asset_class"]), (key, role))
                self.assertEqual(
                    (mat["lighting"], mat["tangent_basis"], mat["shadow_caster"]),
                    expected[role],
                )
                self.assertEqual(mat["uv_set"], 0)
                self.assertEqual(mat["normal_strength"], 0 if role == "ui" else 0.375)
                self.assertEqual(mat["albedo"], asset["render"])
                self.assertEqual(read_png_pure(out / mat["albedo"])[2], pixels)
                for channel in ("albedo", "normal", "orm", "emissive"):
                    self.assertEqual(
                        mat[channel], layout[channel].replace("<key>", key)
                    )
                for channel in ("normal", "orm", "emissive"):
                    self.assertEqual(mat[channel], asset[channel])
                    self.assertIn(mat[channel], archive.namelist())
                    self.assertEqual(read_png_pure(out / mat[channel])[:2], (4, 4))
                normal = read_png_pure(out / mat["normal"])[2]
                emission = read_png_pure(out / mat["emissive"])[2]
                self.assertEqual(normal[:3], bytes((128, 128, 255)))
                self.assertEqual(emission[0], 0)
                if role == "ui":
                    self.assertFalse(any(emission[::4]))
                    self.assertEqual(normal, _solid_rgba(4, 4, 128, 128, 255))
                    self.assertEqual(
                        read_png_pure(out / mat["orm"])[2],
                        _solid_rgba(4, 4, 255, 255, 0),
                    )
                else:
                    self.assertGreater(normal[8 * 4 + 1], 128)
                if role in ("effects", "lights"):
                    self.assertGreater(emission[-4], 0)
                if role == "sprites":
                    self.assertEqual(archive.read(asset["coverage"])[25], 0)
                    self.assertEqual(
                        asset["coverage"], layout["coverage"].replace("<key>", key)
                    )
                    self.assertEqual(
                        read_png_pure(out / asset["coverage"])[2][::4], pixels[3::4]
                    )

    def test_check_detects_stale_data_without_writing(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        src, out, pack = root / "src", root / "out", root / "demo.zip"
        src.mkdir()
        png = encode_png_pure(1, 1, bytes((255, 180, 0, 255)), rgba=True)
        for filename in ("ui_lamp.png", "lamp.png", "stone.png"):
            (src / filename).write_bytes(png)
        rows = modernize_directory(src, out, pk4_out=pack)
        self.assertEqual({row.asset_class for row in rows}, {"ui", "lights", "terrain"})
        for path in ("materials.toml", rows[0].orm_path):
            target = out / path
            original = target.read_bytes()
            target.write_bytes(b"changed")
            with self.assertRaisesRegex(ValueError, path):
                modernize_directory(src, out, check=True)
            self.assertEqual(target.read_bytes(), b"changed")
            target.write_bytes(original)
        with zipfile.ZipFile(pack, "a") as archive:
            archive.writestr("extra.png", png)
        with self.assertRaisesRegex(ValueError, "Archive entries"):
            modernize_directory(src, out, pk4_out=pack, check=True)

    def test_invalid_binding_and_bake_parameters(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        src = root / "src"
        src.mkdir()
        (src / "1x1-1234567890abcdef.png").write_bytes(
            encode_png_pure(1, 1, bytes(4), rgba=True)
        )
        with self.assertRaisesRegex(ValueError, "4x albedo"):
            modernize_directory(src, root / "out")
        for options in (
            {"normal_strength": float("inf")},
            {"normal_strength": -1},
            {"luma_threshold": float("nan")},
            {"chroma_threshold": 1.1},
        ):
            with self.assertRaises(ValueError):
                generate_pbr_maps(1, 1, bytes(4), **options)

    def test_rejects_forbidden_movie_assets(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            src = root / "src"
            src.mkdir()
            (src / "opening-1080.mpg").write_bytes(b"video")
            with self.assertRaises(ValueError):
                modernize_directory(src, root / "out")


if __name__ == "__main__":
    unittest.main()
