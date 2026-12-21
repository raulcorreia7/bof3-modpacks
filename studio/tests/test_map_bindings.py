"""Map memberships from synthetic native uploads and prepared UV geometry."""

import hashlib
import json
import shutil
import tempfile
import unittest
from pathlib import Path

import numpy as np

from terrain_faithful import capture

from ..project.map_bindings import _bounds, selections
from .test_base import terrain_fixture


class MapBindings(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        terrain_fixture(self.root)
        self.catalog = self.root / "work/t1-extracted/catalog"
        self.originals = self.root / "originals/textures.json"
        self.originals.parent.mkdir()

    def record(self, width, height, blend=255):
        pixels = np.full((height, width, 4), (255, 0, 0, blend), dtype=np.uint8)
        return {
            "id": capture(self.root, pixels, 320, 483),
            "width": width,
            "height": height,
            "source_sha256": hashlib.sha256(pixels.tobytes()).hexdigest(),
        }

    def test_exact_and_cell_crop_shared_across_areas(self):
        # A draw can belong to more than one map regardless of pack ownership.
        assets = self.catalog / "assets.jsonl"
        with assets.open("a") as out:
            out.write(assets.read_text().replace("AREA024", "AREA003"))
        meshes = self.root / "work/t2-prepared/meshes"
        shutil.copy(meshes / "world00_area024.glb", meshes / "world00_area003.glb")
        rows = [self.record(16, 16), self.record(64, 32)]
        self.originals.write_text(json.dumps(rows))
        keys = {row["id"] for row in rows}
        self.assertEqual(
            list(selections(self.root, keys)),
            [
                {
                    "id": f"area:{number}",
                    "name": f"Area {number}",
                    "kind": "Map",
                    "keys": sorted(keys),
                }
                for number in ("003", "024")
            ],
        )

    def test_same_rgb_wrong_stp_and_uninstalled_never_match(self):
        exact = self.record(16, 16)
        wrong_flag = self.record(16, 16, blend=0)
        uninstalled = self.record(64, 32)
        self.originals.write_text(json.dumps([exact, wrong_flag, uninstalled]))
        picked = list(selections(self.root, {exact["id"], wrong_flag["id"]}))
        self.assertEqual(picked[0]["keys"], [exact["id"]])
        self.assertEqual(list(selections(self.root, {wrong_flag["id"]})), [])

    def test_missing_and_corrupt_sources(self):
        exact = self.record(16, 16)
        keys = {exact["id"]}
        self.assertEqual(list(selections(self.root, keys)), [])
        self.originals.write_text(json.dumps([exact]))
        (self.catalog / "texture").write_bytes(b"bad")
        with self.assertRaisesRegex(ValueError, "digest mismatch"):
            list(selections(self.root, keys))

    def test_no_cell_guess_across_tile_seams(self):
        quad = (48, 16, 64, 48)
        self.assertEqual(_bounds({quad}), {quad})
        crop = (48, 16, 64, 32)
        self.assertEqual(_bounds({crop}), {crop, (0, 0, 64, 32)})
