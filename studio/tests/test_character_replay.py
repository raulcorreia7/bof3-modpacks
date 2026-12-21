"""Optional live test with MYRIA_BINARY, MYRIA_SEED, BOF3_DISC, BOF3_STUDIO_ROOT.

Use a USA camp slot-one seed directory and an Enhanced build with --shot-present.
Only disposable copies receive the story, boss and camera setup.
"""

import hashlib
import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path
from zipfile import ZipFile

import numpy as np
from PIL import Image

from studio.actors import character_packs
from studio.rendering.comparison import settings
from studio.rendering.widescreen import encounter, myria_saves


def replay(work, name, mod_ids):
    out = work / name
    myria_saves(os.environ["MYRIA_SEED"], out / "saves")
    env = dict(
        os.environ,
        XDG_CONFIG_HOME=str(out),
        XDG_CACHE_HOME=str(out),
        BOF3_SAVE_DIR=str(out / "saves"),
        SDL_VIDEO_DRIVER="offscreen",
        SDL_AUDIO_DRIVER="dummy",
    )
    args = [
        Path(os.environ["MYRIA_BINARY"]).resolve(),
        "--headless",
        "--fast-cd-load",
        *settings("plain"),
        "--mods-dir",
        work / "mods",
        "--mod",
        "cast",
    ]
    for mod in mod_ids:
        args.extend(["--mod", mod])
    if not mod_ids:
        args.extend(["--dump-textures", out / "keys"])
    args.extend(
        [
            "--input",
            work / "route.txt",
            "--frames",
            "4052",
            "--shot",
            "2650,4050",
            "--out",
            out,
            Path(os.environ["BOF3_DISC"]).resolve(),
        ]
    )
    subprocess.run(
        args, cwd=work, env=env, check=True, capture_output=True, timeout=180
    )
    return out


class CharacterReplayTests(unittest.TestCase):
    @unittest.skipUnless(
        all(
            os.getenv(key)
            for key in ("MYRIA_BINARY", "MYRIA_SEED", "BOF3_DISC", "BOF3_STUDIO_ROOT")
        ),
        "requires Enhanced, USA seed, disc and Studio data",
    )
    def test_myria_battle_replaces_real_stp_draws(self):
        with tempfile.TemporaryDirectory() as tmp:
            work = Path(tmp)
            recipe = {"version": 1, "character": "Myria · #181", "edition": "revamp"}
            file = character_packs.build(
                Path(os.environ["BOF3_STUDIO_ROOT"]), recipe, work / "actor.zip"
            )
            with ZipFile(file) as bundle:
                mods = [p for p in bundle.namelist() if p.startswith("mods/")]
                mapping = json.loads(bundle.read("mapping.json"))
                project = json.loads(bundle.read("project.json"))
                for p in mods:
                    bundle.extract(p, work)
            battle = {
                cell["battleKey"]
                for clip in project["clips"]
                for f in clip["frames"]
                for cell in f["cells"]
                if "battleKey" in cell
            }
            encounter(work, "myria")
            original = replay(work, "original", [])
            revised = replay(work, "revamp", [Path(p).stem for p in mods])
            for out in (original, revised):
                result = json.loads((out / "report.json").read_text())
                self.assertEqual(result["reason"], "frames reached")
                self.assertIn(
                    "emi/boss/boss055/16", [i["image"] for i in result["images"]]
                )
            hits = {
                p.stem: p for p in (original / "keys").glob("*.bin") if p.stem in battle
            }
            self.assertGreater(len(hits), 100)
            for key, path in hits.items():
                self.assertEqual(
                    hashlib.sha256(path.read_bytes()).hexdigest(),
                    mapping["draws"][key]["sha256"],
                )

            def difference(tick):
                with (
                    Image.open(original / f"shot-{tick}.png") as a,
                    Image.open(revised / f"shot-{tick}.png") as b,
                ):
                    return (
                        np.asarray(a.convert("RGB")) != np.asarray(b.convert("RGB"))
                    ).any(axis=2)

            self.assertFalse(difference(2650).any())
            changed = difference(4050)
            self.assertGreater(changed.sum(), 100000)
            self.assertFalse(
                changed[:, 760:].any(), "Party and right-side controls changed"
            )
