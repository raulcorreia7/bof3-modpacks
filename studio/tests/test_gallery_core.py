"""Protect the comparison startup index and full offline fallback."""

import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from .. import gallery


class GalleryCore(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.publish = self.enterContext(patch.object(gallery, "publish_site"))

    def read(self):
        script = (self.root / "gallery-core.json").read_text()
        self.assertNotIn("window.galleryCore=", script)
        return json.loads(script)

    def test_preparing_rune_catalog_needs_no_browser_compiler(self):
        gallery.publish_web(self.root, {"packs": [], "sheets": []}, pages=False)
        self.publish.assert_not_called()
        self.assertTrue((self.root / "gallery-core.json").is_file())
        self.assertTrue((self.root / "gallery-characters.json").is_file())

    def test_frontend_refresh_preserves_full_script_and_scene_data(self):
        data = {
            "editions": [{"id": "revamp"}],
            "sceneReference": "original",
            "scenes": [["sharp", "", 5, "Start", 2, 1, False, "a.png", "b.png"]],
            "maps": [{"area": "area024"}],
            "packs": [{"textures": ["16x16-0000000000000001"]}],
            "sheets": [["hero", "Hero", "s0", [["0.png"]]]],
            "characters": {"hero": {"animations": [{}]}},
            "extra": "Do not duplicate unrelated metadata.",
        }
        source = self.root / "gallery.js"
        full = "const data=" + json.dumps(data) + ";\n"
        source.write_text(full)
        gallery.publish_web(self.root)
        core = self.read()
        for key in ("editions", "sceneReference", "scenes", "maps"):
            self.assertEqual(core[key], data[key])
        self.assertEqual(core["deferred"], {"textures": True, "sprites": True})
        self.assertEqual(core["sheets"], [])
        self.assertEqual(core["packs"], [])
        self.assertNotIn("characters", core)
        self.assertNotIn("extra", core)
        self.assertEqual(source.read_text(), full)
        gallery.publish_web(self.root, data)
        self.assertEqual(self.read(), core)

    def test_character_refresh_preserves_frame_mapping_without_gallery_labels(self):
        frames = [
            ["0000.png", 4, 8, 320, 480, 66, "animation 0 step 0"],
            ["0000.png", 0, 0, 320, 480, 33, "animation 0 step 1"],
        ]
        data = {
            "packs": [{"textures": ["16x16-0000000000000001"]}],
            "sheets": [["hero", "Hero", "s0", frames], ["prop", "", "s1", frames]],
            "characters": {
                "hero": {"animations": [{"from": 0, "to": 1, "loopFrom": 1}]}
            },
            "spriteEditions": [{"id": "revamp", "label": "Revamp"}],
            "paletteSheets": {"hero": ["hero_slot0", 3]},
        }
        (self.root / "gallery.js").write_text("const data=" + json.dumps(data) + ";")
        gallery.publish_web(self.root)
        script = (self.root / "gallery-characters.json").read_text()
        self.assertNotIn("window.characterData=", script)
        catalog = json.loads(script)
        self.assertEqual(
            catalog,
            {
                **{
                    k: data[k]
                    for k in ("characters", "spriteEditions", "paletteSheets")
                },
                "sheets": [["hero", "Hero", "s0", [row[:6] for row in frames]]],
            },
        )

    def test_empty_library_does_not_advertise_unavailable_collections(self):
        gallery.publish_web(self.root)
        self.publish.assert_called_once_with(self.root)
        self.assertFalse((self.root / "gallery-core.json").exists())
        gallery.publish_web(self.root, {"packs": [], "sheets": [["bank", "", "", []]]})
        self.assertEqual(self.read()["deferred"], {"textures": False, "sprites": False})
