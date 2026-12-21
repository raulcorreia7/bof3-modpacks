"""Verify artist round trips without modifying the source project."""

import json
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

from PIL import Image

from ..project.interchange import check_frame, export_sprite, import_ase, timeline, tool


class Interchange(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        bank = self.root / "work/t2-prepared/sprites/hero"
        frames = bank / "s0_frames"
        frames.mkdir(parents=True)
        for i in range(2):
            image = Image.new("P", (6, 8))
            image.putpalette([0, 0, 0, 254, 172, 12])
            image.putpixel((1 + i, 4), 1)
            image.save(frames / f"{i:04}.png", transparency=0)
        doc = {
            "frames": [
                {"sourceSize": {"w": 6, "h": 8}, "duration": n} for n in (33, 1001)
            ],
            "meta": {
                "frameTags": [
                    {"name": "Run", "from": 0, "to": 1, "direction": "forward"}
                ],
                "bof3": {"origin": {"x": 2, "y": 7}},
            },
        }
        (bank / "s0.json").write_text(json.dumps(doc))

    def test_hidden_rgb_is_ignored_without_altering_pixels(self):
        frame = timeline(self.root, "hero-s0", "native")["frames"][0]
        with Image.open(frame["file"]) as raw:
            image = raw.convert("RGBA")
        image.putpixel((0, 0), (13, 69, 46, 0))
        check_frame(image, frame)
        self.assertEqual(image.getpixel((0, 0)), (13, 69, 46, 0))
        image.putpixel((0, 0), (13, 69, 46, 1))
        with self.assertRaisesRegex(ValueError, "visible pixels"):
            check_frame(image, frame)

    def test_bad_sheet(self):
        with self.assertRaises(ValueError):
            timeline(self.root, "../hero-s0", "native")

    def test_enemy_anchor(self):
        path = self.root / "work/t2-prepared/sprites/hero/s0.json"
        doc = json.loads(path.read_bytes())
        del doc["meta"]["bof3"]
        doc["meta"]["anchor"] = [3, 5]
        path.write_text(json.dumps(doc))
        data = timeline(self.root, "hero-s0", "native")
        self.assertEqual(data["origin"], {"x": 3, "y": 5})

    def test_scaled_offsets(self):
        folder = self.root / "frames/hero-s0"
        folder.mkdir(parents=True)
        Image.new("RGBA", (4, 4), "blue").save(folder / "0000.png")
        crops = [
            {"file": "0000.png", "offset": [4, 16]},
            {"file": "0000.png", "offset": [8, 16]},
        ]
        (folder / "frames.json").write_text(json.dumps({"scale": 4, "frames": crops}))
        data = timeline(self.root, "hero-s0", "bicubic")
        self.assertEqual(data["origin"], {"x": 8, "y": 28})
        self.assertEqual([frame["x"] for frame in data["frames"]], [4, 8])

    @unittest.skipUnless(shutil.which("aseprite"), "Requires Aseprite")
    def test_ink_and_retime(self):
        source = export_sprite(self.root, "hero-s0", "native", self.root)
        edit = self.root / "edit.aseprite"
        script = self.root / "stroke.lua"
        script.write_text("""
local s=app.sprite
local img=Image(s.width,s.height)
img:drawPixel(3,2,app.pixelColor.rgba(0,255,255,255))
s:newCel(s.layers[2],1,img)
s.frames[1].duration=0.075
s.tags[1].name="Jump"
s:saveAs(app.params.output)
""")
        subprocess.run(
            [
                tool("aseprite"),
                "-b",
                source,
                "--script-param",
                f"output={edit}",
                "--script",
                script,
            ],
            check=True,
        )
        output = self.root / "new"
        output.mkdir()
        import_ase(edit, output)
        data = json.loads((output / "frames.json").read_bytes())
        self.assertEqual(data["meta"]["frameTags"][0]["name"], "Jump")
        self.assertEqual(data["frames"][0]["duration"], 75)
        self.assertEqual(
            data["meta"]["slices"][0]["keys"][0]["pivot"], {"x": 2, "y": 7}
        )
        with Image.open(output / data["frames"][0]["file"]) as image:
            self.assertEqual(image.getpixel((3, 2)), (0, 255, 255, 255))
            self.assertEqual(image.getpixel((1, 4)), (254, 172, 12, 255))
