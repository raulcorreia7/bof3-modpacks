# SPDX-License-Identifier: LicenseRef-MITNC-1.0
"""Unit tests for tools/modernize_assets.py companion PBR generation and deduplication."""

from __future__ import annotations

import json
import shutil
import struct
import subprocess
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
    ModernizeOptions,
    PbrParams,
    _png_chunk,
    classify_material,
    complete_terrain,
    encode_png_pure,
    generate_pbr_maps,
    modernize_directory,
    read_png_pure,
)
from tools.verify import png_size
from tools.verify_models import verify_model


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

    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + _png_chunk(b"IHDR", ihdr)
        + _png_chunk(b"IDAT", zlib.compress(bytes(raw), level=6))
        + _png_chunk(b"IEND", b"")
    )


def solid_rgba(width: int, height: int, rgba: tuple[int, int, int, int]) -> bytes:
    return bytes(rgba) * (width * height)


def _solid_rgba(width: int, height: int, r: int, g: int, b: int, a: int = 255) -> bytes:
    return solid_rgba(width, height, (r, g, b, a))


def assert_rejects_movie_asset(case: unittest.TestCase, runner) -> None:
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        src = root / "src"
        src.mkdir()
        (src / "opening-1080.mpg").write_bytes(b"video")
        with case.assertRaises(ValueError):
            runner(src, root / "out")


class PngTests(unittest.TestCase):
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

    def test_corrupt_companion_png_is_rejected(self):
        png = encode_png_pure(1, 1, bytes(3), rgba=False)
        self.assertEqual(png_size(png, "map"), (1, 1))
        for data in (png[:-1], png + b"extra", png[:16] + b"X" + png[17:]):
            with self.assertRaises(ValueError):
                png_size(data, "map")


class ModernizeAssetsTests(unittest.TestCase):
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

    def test_deduplication_schema1_and_deterministic_zip(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            src = root / "src"
            src.mkdir()
            png_bytes = encode_png_pure(
                4, 4, _solid_rgba(4, 4, 255, 140, 20), rgba=True
            )
            (src / "lantern_a.png").write_bytes(png_bytes)
            (src / "lantern_b.png").write_bytes(png_bytes)

            pack_a = root / "a.zip"
            pack_b = root / "b.zip"
            res_a = modernize_directory(
                src,
                root / "out_a",
                ModernizeOptions(pack_id="test-pbr", pack_out=pack_a, pure_python=True),
            )
            res_b = modernize_directory(
                src,
                root / "out_b",
                ModernizeOptions(pack_id="test-pbr", pack_out=pack_b, pure_python=True),
            )
            self.assertEqual(len(res_a), 1)
            self.assertEqual(res_a, res_b)
            self.assertEqual(pack_a.read_bytes(), pack_b.read_bytes())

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

            with zipfile.ZipFile(pack_a) as zf:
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
        options = ModernizeOptions(pbr=PbrParams(normal_strength=0.375), pack_out=pack)
        generated = modernize_directory(src, out, options)
        self.assertEqual(
            generated,
            modernize_directory(
                src,
                out,
                ModernizeOptions(
                    pbr=options.pbr, pack_out=pack, check=True, pure_python=True
                ),
            ),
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

    def test_mineral_and_ui_policy_across_classes(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        src, out = root / "in", root / "out"
        roles = {"lights", "sprites", "effects", "terrain", "models", "ui"}
        png = encode_png_pure(2, 2, _solid_rgba(2, 2, 180, 90, 240), rgba=True)
        for role in roles:
            folder = src / role
            folder.mkdir(parents=True)
            for name in ("chrysm_glow", "chrysm_dragon_gene"):
                (folder / f"{name}.png").write_bytes(png)
        rows = modernize_directory(src, out)
        # Identical artwork may share a key only if the material also matches.
        self.assertEqual(len(rows), 11)
        self.assertEqual({row.asset_class for row in rows}, roles)
        for row in rows:
            ui = row.asset_class == "ui"
            self.assertEqual(row.material_class, "ui" if ui else "crystal")
            self.assertFalse(any(read_png_pure(out / row.orm_path)[2][2::4]))
            expected_gain = (
                0.0 if ui else (0.85 if "dragon_gene" in row.sources[0] else 0.55)
            )
            self.assertEqual(row.emissive_gain, expected_gain)
            rgb = read_png_pure(out / row.emissive_path)[2]
            self.assertEqual(any(rgb[:3]), not ui)
            if ui:
                self.assertEqual(len(row.sources), 2)
        (src / "hp_warning.png").write_bytes(png)
        override = modernize_directory(
            src, root / "lights", ModernizeOptions(asset_class="lights")
        )
        self.assertEqual(
            sum(len(r.sources) for r in override if r.asset_class == "ui"), 3
        )

    def test_terrain_pairs_use_only_proven_aliases(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        draws = root / "draws"
        (draws / "other").mkdir(parents=True)
        direct, linked, mixed, unknown = keys = [f"1x1-{n:016x}" for n in range(4)]
        raw = "tex-1x1-0000000000000010"
        bank = root / "bank.zip"
        native = encode_png_pure(1, 1, bytes((128, 128, 255)), rgba=False)
        with zipfile.ZipFile(bank, "w") as archive:
            for key in keys:
                archive.writestr(
                    f"media/render/{key}.png",
                    encode_png_pure(4, 4, _solid_rgba(4, 4, 50, 100, 150), rgba=True),
                )
            for key in (raw, direct):
                for layer in ("normals", "orm"):
                    archive.writestr(f"media/{layer}/{key}.png", native)

        def record(folder, key, alias):
            (folder / f"{key}.json").write_text(
                json.dumps({"id": key, "raw_id": alias})
            )

        record(draws, linked, raw)
        record(draws, mixed, raw)
        record(draws / "other", mixed, "tex-1x1-0000000000000011")
        result = complete_terrain([bank], root / "a", draws=draws)
        self.assertEqual(
            result,
            {"renders": 4, "direct": 1, "aliased": 1, "generated": 2, "archives": 1},
        )
        self.assertEqual(
            result, complete_terrain([bank], root / "b", draws=draws, jobs=2)
        )
        (extra,) = (root / "a").glob("*.zip")
        self.assertEqual(extra.read_bytes(), (root / "b" / extra.name).read_bytes())
        with zipfile.ZipFile(extra) as archive:
            self.assertEqual(
                set(archive.namelist()),
                {"mod.toml"}
                | {
                    f"media/{layer}/{key}.png"
                    for layer in ("normals", "orm")
                    for key in (mixed, unknown)
                },
            )
        report = complete_terrain([bank, extra], root / "c", draws=draws)
        self.assertEqual((report["direct"], report["generated"]), (3, 0))
        record(draws, linked, raw.replace("1x1", "2x1"))
        with self.assertRaisesRegex(ValueError, "Invalid draw alias"):
            complete_terrain([bank], root / "bad", draws=draws)
        with zipfile.ZipFile(bank, "a") as archive:
            archive.writestr(f"media/normals/{unknown}.png", native)
        with self.assertRaisesRegex(ValueError, "paired"):
            complete_terrain([bank], root / "bad")

    def test_model_companions_and_tangent_rebake(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        src = root / "models"
        src.mkdir()
        views, accessors, images = [], [], []
        data = bytearray()

        def append(blob):
            views.append(
                {"buffer": 0, "byteOffset": len(data), "byteLength": len(blob)}
            )
            data.extend(blob)
            data.extend(bytes(-len(data) % 4))
            return len(views) - 1

        for width, values in (
            (3, [0, 0, 0, 1, 0, 0, 0, 1, 0]),
            (3, [0, 0, 1] * 3),
            (2, [0, 1, 1, 1, 0, 0]),
            (4, [0, 1, 0, 1] * 3),
            (1, [0, 1, 2]),
        ):
            scalar = width == 1
            blob = struct.pack("<3H" if scalar else f"<{3 * width}f", *values)
            accessors.append(
                {
                    "bufferView": append(blob),
                    "count": 3,
                    "componentType": 5123 if scalar else 5126,
                    "type": "SCALAR" if scalar else f"VEC{width}",
                }
            )
        for channel in range(4):
            png = encode_png_pure(1, 1, bytes([channel] * 3), rgba=False)
            images.append({"bufferView": append(png), "mimeType": "image/png"})
        material = {
            "pbrMetallicRoughness": {
                "baseColorTexture": {"index": 0},
                "metallicRoughnessTexture": {"index": 2},
            },
            "normalTexture": {"index": 1},
            "occlusionTexture": {"index": 1},
            "emissiveTexture": {"index": 3},
        }
        attrs = {"POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2, "TANGENT": 3}
        doc = {
            "asset": {"version": "2.0"},
            "buffers": [{"byteLength": len(data)}],
            "bufferViews": views,
            "accessors": accessors,
            "images": images,
            "textures": [{"source": i} for i in range(4)],
            "materials": [material],
            "meshes": [
                {"primitives": [{"attributes": attrs, "indices": 4, "material": 0}]}
            ],
        }

        def model():
            meta = json.dumps(doc).encode()
            meta += b" " * (-len(meta) % 4)
            return (
                struct.pack(
                    "<4sIII4s",
                    b"glTF",
                    2,
                    28 + len(meta) + len(data),
                    len(meta),
                    b"JSON",
                )
                + meta
                + struct.pack("<I4s", len(data), b"BIN\0")
                + data
            )

        source = src / "triangle.glb"
        source.write_bytes(model())
        with self.assertRaisesRegex(ValueError, "packed ORM"):
            verify_model(source)
        material["occlusionTexture"]["index"] = 2
        material["normalTexture"]["texCoord"] = 1
        source.write_bytes(model())
        with self.assertRaisesRegex(ValueError, "TEXCOORD_0"):
            verify_model(source)
        if not shutil.which("blender"):
            self.skipTest("Tangent integration requires Blender")
        material["normalTexture"]["texCoord"] = 0
        source.write_bytes(model())

        def run(*args):
            return subprocess.run(
                [
                    "blender",
                    "-b",
                    "--factory-startup",
                    "-t",
                    "1",
                    "--python-exit-code",
                    "1",
                    "--python",
                    ROOT / "tools/verify_models.py",
                    "--",
                    *args,
                ],
                check=False,
                capture_output=True,
                text=True,
            )

        tangent = views[3]["byteOffset"]
        struct.pack_into("<f", data, tangent + 12, -1)
        mirrored = src / "wrong-sign.glb"
        mirrored.write_bytes(model())
        fail = run(src)
        self.assertNotEqual(fail.returncode, 0)
        self.assertIn("MikkTSpace mismatch", fail.stdout + fail.stderr)
        self.assertIn("Cotangent handedness", fail.stdout + fail.stderr)
        mirrored.unlink()
        for i in range(3):
            struct.pack_into("<4f", data, tangent + i * 16, 1, 0, 0, 1)
        output = root / "rebaked"
        for args in ((src, "--rebake-dir", output), (output,)):
            result = run(*args)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual((output / source.name).read_bytes(), model())

    def test_check_detects_stale_data_without_writing(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        src, out, pack = root / "src", root / "out", root / "demo.zip"
        src.mkdir()
        png = encode_png_pure(1, 1, bytes((255, 180, 0, 255)), rgba=True)
        for filename in ("ui_lamp.png", "lamp.png", "stone.png"):
            (src / filename).write_bytes(png)
        rows = modernize_directory(src, out, ModernizeOptions(pack_out=pack))
        self.assertEqual({row.asset_class for row in rows}, {"ui", "lights", "terrain"})
        for path in ("materials.toml", rows[0].orm_path):
            target = out / path
            original = target.read_bytes()
            target.write_bytes(b"changed")
            with self.assertRaisesRegex(ValueError, path):
                modernize_directory(src, out, ModernizeOptions(check=True))
            self.assertEqual(target.read_bytes(), b"changed")
            target.write_bytes(original)
        with zipfile.ZipFile(pack, "a") as archive:
            archive.writestr("extra.png", png)
        with self.assertRaisesRegex(ValueError, "Archive entries"):
            modernize_directory(src, out, ModernizeOptions(pack_out=pack, check=True))

    def test_invalid_binding_and_bake_parameters(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        src = root / "src"
        src.mkdir()
        (src / "1x1-1234567890abcdef.png").write_bytes(
            encode_png_pure(1, 1, bytes(4), rgba=True)
        )
        with self.assertRaisesRegex(ValueError, "4x albedo"):
            modernize_directory(src, root / "out")
        for params in (
            PbrParams(normal_strength=float("inf")),
            PbrParams(normal_strength=-1),
            PbrParams(luma_threshold=float("nan")),
            PbrParams(chroma_threshold=1.1),
        ):
            with self.assertRaises(ValueError):
                generate_pbr_maps(1, 1, bytes(4), params=params)

    def test_rejects_forbidden_movie_assets(self) -> None:
        assert_rejects_movie_asset(self, modernize_directory)


if __name__ == "__main__":
    unittest.main()
