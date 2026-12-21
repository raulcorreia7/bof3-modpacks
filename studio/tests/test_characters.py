import json
import tempfile
import unittest
from pathlib import Path

from studio.actors.characters import build, identify, motion


class CharacterTests(unittest.TestCase):
    def test_identity_and_facing(self):
        self.assertEqual(identify("plchar_pl012", 1), ("Field", "Nina (young)"))
        self.assertEqual(identify("bplchar_brtu247", 1), ("Battle", "Rei (Weretiger)"))
        self.assertEqual(identify("bplchar_brtd247", 0), ("Battle", "Garr"))
        self.assertEqual(identify("enemy_009", 0)[0], "Other")
        self.assertEqual(motion("plchar_pl012", 0, 9, 6), "Walk · Right")
        self.assertEqual(motion("plchar_pl012", 0, 9, 3), "Animation 09")
        self.assertEqual(motion("bplchar_bplu012", 0, 13, 1), "Downed · 13")
        self.assertEqual(motion("bplchar_bpld012", 0, 13, 16), "Animation 13")

    def test_only_exact_clips_share_a_reference(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            frames = root / "frames"
            names = ["plchar_pl015-s0", "plchar_pl012-s0"]
            for i, name in enumerate(names):
                folder = frames / name
                folder.mkdir(parents=True)
                file = f"{i}.png"
                (folder / file).write_bytes(b"same")
                (folder / "2.png").write_bytes(b"different")
                f = {"file": file, "offset": [0, 0], "size": [1, 1], "duration": 100}
                variants = [
                    f,
                    dict(f, duration=99),
                    dict(f, offset=[0, 1]),
                    dict(f, file="2.png"),
                ]
                tags = [{"from": n, "to": n, "direction": "forward"} for n in range(4)]
                tags.append(dict(tags[0], direction="reverse"))
                doc = {"scale": 4, "frames": variants, "tags": tags}
                (folder / "frames.json").write_text(json.dumps(doc))
            (frames / "index.json").write_text(
                json.dumps([{"folder": name} for name in names])
            )
            sheets = build(root)["sheets"]
            for name in names:
                for n, clip in enumerate(sheets[name]["animations"]):
                    self.assertEqual(clip["aliases"], 2)
                    self.assertEqual(clip["canonical"], f"plchar_pl012-s0#{n}")
            tags[0]["to"] = 4
            (folder / "frames.json").write_text(json.dumps(doc))
            with self.assertRaisesRegex(ValueError, "Invalid frame range"):
                build(root)

    def test_enemy_identity_and_distinct_loop_points(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            name = "enemy_002_00-s0"
            folder = root / "frames" / name
            folder.mkdir(parents=True)
            (folder.parent / "index.json").write_text(json.dumps([{"folder": name}]))
            (root / "enemies.json").write_text(
                json.dumps({name: {"group": "Enemies", "character": "Ripper"}})
            )
            (folder / "0.png").write_bytes(b"sprite")
            frame = {"size": [1, 1], "offset": [0, 0], "file": "0.png", "duration": 50}
            tag = {
                "direction": "forward",
                "name": "Action",
                "from": 0,
                "to": 1,
                "loopFrom": 1,
            }
            doc = {
                "scale": 4,
                "frames": [frame, frame],
                "tags": [tag, dict(tag, loopFrom=0)],
            }
            (folder / "frames.json").write_text(json.dumps(doc))
            sheet = build(root)["sheets"][name]
            self.assertEqual(sheet["character"], "Ripper")
            action = sheet["animations"][0]
            self.assertEqual(action["loopFrom"], 1)
            self.assertEqual(action["name"], "Action")
            self.assertEqual(action["aliases"], 1)
