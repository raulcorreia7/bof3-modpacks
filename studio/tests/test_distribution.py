"""Consistency of public commands, editor routes and the shared stage catalog."""

import json
import unittest
from importlib.util import find_spec
from pathlib import Path

from .. import __main__, desktop, pipeline
from ..paths import STUDIO_DIR


class Distribution(unittest.TestCase):
    def test_desktop_and_rune_links_are_unambiguous(self):
        tools = json.loads((STUDIO_DIR / "navigation.json").read_bytes())
        self.assertEqual(desktop.TABS, tuple(t["id"] for t in tools))
        self.assertEqual(len(desktop.TABS), len(set(desktop.TABS)))
        routes = {}
        for tool in tools:
            with self.subTest(tab=tool["id"]):
                self.assertRegex(tool["id"], r"^[a-z][a-z0-9_-]*$")
                for key in (tool["id"], tool["title"], *tool["aliases"]):
                    self.assertTrue(key and key.isprintable())
                    existing = routes.setdefault(key.casefold(), tool["id"])
                    self.assertEqual(existing, tool["id"], key)

    def test_stage_ids_are_unique_and_have_descriptions(self):
        stages = pipeline.CATALOG["stages"]
        self.assertEqual([row["id"] for row in stages], list(pipeline.STAGES))
        for row in stages:
            self.assertTrue(row["label"].strip() and row["description"].strip())

    def test_public_commands_are_unique_and_installed(self):
        commands = set()
        for label, modules in __main__.MODULES.items():
            for command, module in zip(__main__.STAGES[label], modules, strict=True):
                with self.subTest(command=command):
                    self.assertNotIn(command, commands)
                    commands.add(command)
                    spec = find_spec(f"studio.{module}")
                    self.assertIsNotNone(spec)
                    self.assertIsNotNone(spec.origin)
                    self.assertTrue(Path(spec.origin).is_relative_to(STUDIO_DIR))
