"""Portable Enhanced checkouts, image selection and launcher overrides."""

import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from .. import launch, paths, replay
from ..rendering import routes


class PathsTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.mods = self.root / "art tools"
        self.enhanced = self.root / "other" / "game checkout"
        self.tree = self.root / "private archive"
        self.cues = self.root / "decomp/inputs/external"
        self.enterContext(patch.object(paths, "MODS_DIR", self.mods))
        self.enterContext(patch.object(routes, "ROUTES", self.mods / "build/routes"))
        self.enterContext(patch.dict(os.environ, {}, clear=True))

    def test_asset_cli_selection_is_shared_by_the_editors(self):
        bundled = self.mods / "build/tools/bof3"
        override = self.root / "installed codec"
        for path in (bundled, override):
            path.parent.mkdir(parents=True, exist_ok=True)
            path.touch(mode=0o700)
        self.assertEqual(paths.bof3_tool(), str(bundled))
        os.environ["BOF3_TOOL"] = str(override)
        self.assertEqual(paths.bof3_tool(), str(override))
        self.assertEqual(paths.bof3_tool(bundled), str(bundled))
        self.assertIsNone(paths.bof3_tool(self.root / "missing"))

    def test_explicit_checkout_supplies_routes_and_overlay_data(self):
        os.environ["BOF3_ENHANCED_ROOT"] = str(self.enhanced)
        bundled = self.enhanced / "third_party/bof3-decomp"
        bundled.mkdir(parents=True)
        self.cues.mkdir(parents=True)
        self.assertEqual(paths.decomp_root(), bundled)
        self.assertEqual(
            paths.binary(), self.enhanced / "build/linux-x64/bin/bof3-enhanced"
        )
        for idx, home in enumerate((self.enhanced, self.root / "secondary")):
            os.environ["BOF3_ENHANCED_ROOT"] = str(home)
            tool = home / "tools/route.py"
            tool.parent.mkdir(parents=True)
            tool.write_text(
                "from types import SimpleNamespace\n"
                "from pathlib import Path\n"
                "ROUTES_DIR=Path(__file__).parent\n"
                f"def load(path): return SimpleNamespace(flat='checkout {idx}')\n"
            )
            route = routes.ensure_route(f"fixture-{idx}")
            self.assertEqual(route.parent, self.mods / "build/routes")
            self.assertEqual(route.read_text(), f"checkout {idx}")
        self.assertIsNone(paths.tree())

    def test_tree_does_not_change_checkout_or_override_disc(self):
        os.environ["BOF3_TREE"] = str(self.tree)
        self.assertEqual(paths.enhanced_root(), self.root / "enhanced")
        self.assertEqual(paths.disc(), self.tree)
        with self.assertRaisesRegex(ValueError, "BOF3_DISC"):
            paths.disc(allow_tree=False)
        image = self.root / "media/US game.cue"
        os.environ["BOF3_DISC"] = str(image)
        self.assertEqual(paths.disc(), image)
        self.assertEqual(paths.disc(allow_tree=False), image)
        self.assertEqual(paths.disc(Path("chosen.cue")), Path("chosen.cue"))

    def test_local_fallback_requires_unique_usa_cue(self):
        self.cues.mkdir(parents=True)
        for name in ("EU.cue", "test-USA.cue"):
            (self.cues / name).touch()
        self.assertEqual(paths.disc(), self.cues / "test-USA.cue")
        (self.cues / "duplicate-USA.cue").touch()
        with self.assertRaisesRegex(ValueError, "--disc"):
            paths.disc()

    def test_launcher_prefers_flags_over_environment(self):
        library = self.root / "illustrations"
        engine = self.root / "release binary"
        os.environ.update(
            BOF3_BINARY=str(engine),
            BOF3_TREE=str(self.tree),
            BOF3_MODPACKS_ROOT=str(library),
            BOF3_ENHANCED_ROOT=str(self.enhanced),
        )
        with patch.object(launch, "run") as run:
            launch.main(["--control", "original"])
            args = run.call_args.args[0]
            self.assertEqual(
                (args.binary, args.disc, args.root), (engine, self.tree, library)
            )
            launch.main(
                [
                    "--control",
                    "original",
                    "--binary",
                    "local",
                    "--disc",
                    "a.cue",
                    "--root",
                    "art",
                ]
            )
            args = run.call_args.args[0]
            self.assertEqual(
                (args.binary, args.disc, args.root),
                (Path("local"), Path("a.cue"), Path("art").resolve()),
            )
        command = replay.command(
            "revamp",
            "balanced",
            ["--headless"],
            binary=engine,
            disc=self.tree,
            root=library,
        )
        for flag, path in (
            ("--binary", engine),
            ("--disc", self.tree),
            ("--root", library),
        ):
            self.assertLess(command.index(flag), command.index("--"))
            self.assertEqual(command[command.index(flag) + 1], path)
