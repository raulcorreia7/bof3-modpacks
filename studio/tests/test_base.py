"""Fresh first release from synthetic T1 uploads, T2 UVs and Enhanced captures."""

import argparse
import hashlib
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import numpy as np
from PIL import Image

from .. import materials
from ..artwork import surface
from ..project import base
from ..sources import load_sources
from ..verify import verify_map_previews, verify_textures
from .test_extend import capture


def terrain_fixture(root):
    catalog = root / "work/t1-extracted/catalog"
    catalog.mkdir(parents=True)
    entries = []
    for kind, address, data in (
        ("texture", "0x0a081000", bytes([1]) * 262144),
        ("palette", "0x80033e00", b"\x00\x00\x1f\x80" + bytes(508)),
    ):
        (catalog / kind).write_bytes(data)
        entries.append(
            {
                "role": "raw",
                "slot": len(entries),
                "type": kind,
                "output": kind,
                "source": "BIN/WORLD00/AREA024.EMI",
                "load_arg": address,
                "sha256": hashlib.sha256(data).hexdigest(),
            }
        )
    (catalog / "assets.jsonl").write_text(
        "".join(json.dumps(r) + "\n" for r in entries)
    )
    meshes = root / "work/t2-prepared/meshes"
    meshes.mkdir(parents=True)
    # The second quad is entirely shade zero. It must not publish a second tile.
    uv = np.array([[0, 0], [15, 0], [0, 15], [15, 15]], dtype="<f4")
    coords = np.concatenate((uv, uv + 64)).astype("<f4") / 256
    colors = np.ones((8, 4), dtype="<f4")
    colors[4:, :3] = 0
    geometry = coords.tobytes() + colors.tobytes()
    doc = {
        "asset": {
            "version": "2.0",
            "extras": {"bof3": {"geometry_bytes": len(geometry), "quad_count": 2}},
        },
        "meshes": [
            {
                "primitives": [
                    {"attributes": {"TEXCOORD_0": 0, "COLOR_0": 1}, "material": 0}
                ]
            }
        ],
        "materials": [{"pbrMetallicRoughness": {"baseColorTexture": {"index": 0}}}],
        "textures": [{"source": 0}],
        "accessors": [
            {"bufferView": i, "componentType": 5126, "type": kind, "count": 8}
            for i, kind in enumerate(("VEC2", "VEC4"))
        ],
        "buffers": [{}],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": coords.nbytes},
            {"buffer": 0, "byteOffset": coords.nbytes, "byteLength": colors.nbytes},
            {"buffer": 0},
        ],
        "images": [
            {
                "bufferView": 2,
                "extras": {"bof3": {"page": [320, 256], "clut": [0, 483]}},
            }
        ],
    }
    base.write_map(meshes / "world00_area024.glb", doc, geometry, bytearray(geometry))
    return geometry


class FreshBase(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name) / "project"

    def run_base(self, *args):
        with patch.object(sys, "argv", ["base", str(self.root), *args]):
            base.main()

    def test_interface_pages_stream_individually_even_with_a_world_model(self):
        self.root.mkdir()
        files = [capture(self.root, color) for color in (1, 2)]
        with patch.object(base, "padded_rgb", wraps=base.padded_rgb) as read:
            rendered = base.render_group(files, "lettering", self.root, object())
            self.assertEqual(next(rendered), files[0].with_suffix(".png"))
            self.assertEqual(read.call_count, 1)
            self.assertEqual(list(rendered), [files[1].with_suffix(".png")])

    def test_disc_only(self):
        geometry = terrain_fixture(self.root)
        with patch.object(base, "capture_routes", side_effect=AssertionError):
            self.run_base("--routes", "none", "--area", "area024")
        verify_textures(self.root, "faithful", complete=True, pixels=True)
        captures = load_sources(self.root / "sources.json")
        self.assertEqual({key.split("-")[0] for key in captures}, {"16x16", "64x32"})
        for path in captures.values():
            self.assertEqual(path.read_bytes()[:4], bytes([255, 0, 0, 255]))
        area = self.root / "maps/area024"
        doc, binary = base.read_map(area / "area024.glb")
        self.assertEqual(binary[8 : 8 + len(geometry)], geometry)
        self.assertEqual(doc["asset"]["extras"]["bof3"]["texture_scale"], 4)
        with Image.open(area / "page-320-clut-483.png") as atlas:
            self.assertEqual(atlas.size, (1024, 1024))
            self.assertEqual(atlas.getpixel((1, 1)), (255, 0, 0, 255))
            self.assertEqual(atlas.getpixel((259, 259))[3], 0)
        rows = json.loads((area.parent / "index.json").read_bytes())
        self.assertEqual(rows[0]["packs"], ["faithful-terrain-020-01.pk4"])

    def test_complete_map_previews_share_geometry_and_4x_pages(self):
        terrain_fixture(self.root)
        self.run_base("--routes", "none", "--area", "area024")
        preview = self.root / "maps/area024/area024.glb"
        pbr = self.root / "materials/area024.glb"
        pbr.parent.mkdir()
        materials.export(preview, pbr, 0.88, 0.25)
        doc, _ = materials.read_map(pbr)
        material = doc["materials"][0]
        self.assertEqual(
            material["extras"]["bof3"],
            {
                "uv_set": 0,
                "tangent_basis": "uv",
                "lighting": "ground",
                "shadow_caster": True,
            },
        )
        material["normalTexture"] = {"index": 0, "texCoord": 1}
        with self.assertRaisesRegex(ValueError, "TEXCOORD_0"):
            materials.validate_bindings(doc)
        del material["normalTexture"]
        doc["meshes"][0]["primitives"][0]["attributes"]["TANGENT"] = 0
        with self.assertRaisesRegex(ValueError, "VEC4"):
            materials.validate_bindings(doc)
        relief = self.root / "relief/area024.glb"
        with self.assertRaises(FileNotFoundError):
            verify_map_previews(self.root)
        relief.parent.mkdir()
        surface.export(pbr, relief.parent, 0)
        verify_map_previews(self.root)
        data = bytearray(relief.read_bytes())
        data[-8] ^= 1
        relief.write_bytes(data)
        with self.assertRaisesRegex(ValueError, "relief payload"):
            verify_map_previews(self.root)
        (preview.parent / "page-320-clut-483.png").write_bytes(b"edited")
        with self.assertRaisesRegex(ValueError, "page-320"):
            verify_map_previews(self.root)

    def test_corrupt_upload(self):
        terrain_fixture(self.root)
        (self.root / "work/t1-extracted/catalog/palette").write_bytes(b"bad")
        with self.assertRaisesRegex(ValueError, "digest mismatch"):
            self.run_base("--routes", "none")
        self.assertEqual(list(self.root.iterdir()), [self.root / "work"])

    def test_title_capture(self):
        def run(cmd, *, cwd, env, **kwargs):
            self.assertEqual(Path(env["BOF3_SAVE_DIR"]).parent, cwd)
            self.assertEqual(Path(env["XDG_CONFIG_HOME"]), cwd)
            self.assertIn("--headless", cmd)
            folder = cmd[cmd.index("--dump-textures") + 1]
            folder.mkdir()
            capture(folder, 60)
            log = cmd[cmd.index("--out") + 1]
            log.mkdir()
            (log / "report.json").write_text('{"reason":"frames reached"}')

        script = argparse.Namespace(flat="wait vblanks 1", requires=[])
        tools = {"load": lambda _: script, "ROUTES_DIR": self.root.parent}
        with (
            patch.object(base.routes, "_route_tool", return_value=tools),
            patch.object(base.subprocess, "run", side_effect=run),
        ):
            self.run_base(
                "--routes", "title", "--no-terrain", "--disc", str(self.root.parent)
            )
        verify_textures(self.root, "faithful", complete=True, pixels=True)

    def test_repeated_draw_keeps_first_metadata(self):
        seen = set()
        parent = self.root.parent
        self.root.mkdir()
        for name in ("menu", "party"):
            folder = parent / name
            folder.mkdir()
            path = capture(folder, 10)
            base.retain(folder, name, self.root, seen)
        self.assertEqual(seen, {path.stem})
        self.assertTrue((self.root / "menu" / path.name).exists())
        self.assertFalse((self.root / "party").exists())
