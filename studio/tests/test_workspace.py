"""Revisions, rollback and export against an isolated project."""

import base64
import json
import os
import tempfile
import unittest
from io import BytesIO
from pathlib import Path
from unittest.mock import patch
from zipfile import ZipFile

from PIL import Image

from faithful import catalog
from pack_writer import write_pack

from .. import desktop
from ..project import browser, workspace
from ..project.store import project
from .test_mix import A, B, C, entries, png


class Workspace(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name).resolve()
        self.objects = self.root / "projects/studio/objects"
        self.art = self.root / "texture.png"
        self.art.write_bytes(png("RGBA", (2, 1), "blue"))
        for edition in ("faithful", "revamp"):
            packs = self.root / "editions" / edition / "packs"
            packs.mkdir(parents=True)
            name = edition + "-party-01"
            write_pack(packs / (name + ".pk4"), entries(name, [A, B], "red"))
            catalog(packs, edition)

    def cli(self, *args):
        return workspace.execute(
            workspace.arguments(["--root", str(self.root), *map(str, args)])
        )

    def test_revision_lineage_and_duplicate_payloads(self):
        first = self.cli("import", self.art, "--key", A)["items"][0]
        identity = first["id"]
        self.cli("import", self.art)
        self.assertEqual(len(list(self.objects.iterdir())), 1)
        self.art.write_bytes(png("RGB", (4, 2), "green"))
        self.cli("replace", identity, self.art)
        self.cli("process", identity, "revamp")
        item = self.cli("process", identity, "clarity")["items"][0]
        self.assertEqual(item["versions"], 4)
        with Image.open(item["path"]) as image:
            self.assertEqual(image.size, (16, 8))
        item = self.cli("process", identity, "original")["items"][0]
        self.assertEqual(Path(item["path"]).read_bytes(), self.art.read_bytes())
        self.assertNotEqual(item["source"], item["path"])
        item = self.cli("revert", identity, 1)["items"][0]
        self.assertEqual(item["source"], item["path"])
        self.assertEqual(item["versions"], 6)
        self.assertTrue(self.cli("remove", identity)["items"][0]["removed"])
        for command in [("replace", self.art), ("revert", 1), ("bind", B)]:
            with self.assertRaisesRegex(ValueError, "Restore"):
                self.cli(command[0], identity, command[1])
        self.assertFalse(self.cli("restore", identity)["items"][0]["removed"])
        self.assertEqual(self.cli("bind", identity, "-")["items"][0]["key"], "")

    def test_failed_import_rolls_back_only_new_objects(self):
        existing = Path(self.cli("import", self.art)["items"][0]["path"])
        text = self.root / "shader.glsl"
        text.write_text("void main(){}")
        with self.assertRaises(ValueError):
            self.cli("import", self.art, text, self.root / "absent.txt")
        self.assertEqual(list(self.objects.iterdir()), [existing])
        self.assertEqual(len(self.cli("list")["items"]), 1)
        for file, key in [(text, A), (self.art, C)]:
            with self.assertRaises(ValueError):
                self.cli("import", file, "--key", key)
        self.art.write_bytes(png("RGBA", (1, 2), "blue"))
        with self.assertRaisesRegex(ValueError, "aspect ratio"):
            self.cli("import", self.art, "--key", A)
        self.assertEqual(list(self.objects.iterdir()), [existing])

    def test_identical_bindings_need_selection(self):
        row = self.cli("import", self.art, "--key", A)["items"][0]
        self.cli("import", self.art, "--key", A)
        dest = self.root / "result.zip"
        with self.assertRaisesRegex(ValueError, "Two active items"):
            self.cli("export", dest, "--runtime")
        self.assertFalse(dest.exists())
        self.cli("export", dest, "--runtime", "--id", row["id"])
        with self.assertRaisesRegex(ValueError, "new ZIP"):
            self.cli("export", dest, "--runtime", "--id", row["id"])

    def test_exact_pinned_selection_rejects_rebinding_and_new_revisions(self):
        first = self.cli("import", self.art, "--key", A)["items"][0]["id"]
        second = self.cli("import", self.art, "--key", B)["items"][1]["id"]
        self.cli("import", self.art)
        selection = [
            "--id",
            first,
            "--expect",
            f"{first}:1:{A}",
            "--id",
            second,
            "--expect",
            f"{second}:1:{B}",
        ]
        backup = self.root / "pins.zip"
        self.cli("export", backup, *selection)
        with ZipFile(backup) as bundle:
            items = json.loads(bundle.read("project.json"))["items"]
            self.assertEqual([i["id"] for i in items], [first, second])
        target = self.root / "runtime.zip"
        self.cli("bind", first, "-")
        with self.assertRaisesRegex(ValueError, "selection changed"):
            self.cli("export", target, "--runtime", *selection)
        self.cli("bind", first, A)
        self.cli("replace", second, self.art)
        with self.assertRaisesRegex(ValueError, "selection changed"):
            self.cli("export", target, *selection)
        self.assertFalse(target.exists())

    def test_deterministic_runtime_reuses_owner_and_keeps_masks(self):
        for key in (B, A):
            self.cli("import", self.art, "--key", key)
        files = [self.root / name for name in ("first.zip", "second.zip")]
        self.cli("export", files[0], "--runtime")
        with patch.object(Path, "hardlink_to", side_effect=OSError("other volume")):
            self.cli("export", files[1], "--runtime")
        self.assertEqual(files[0].read_bytes(), files[1].read_bytes())
        with ZipFile(files[0]) as bundle:
            name = "revamp-party-01.pk4"
            self.assertEqual(
                json.loads(bundle.read("project.json"))["owners"], {name: [A, B]}
            )
            self.assertNotIn(os.fsencode(self.root), bundle.read("project.json"))
            with ZipFile(BytesIO(bundle.read("mods/" + name))) as archive:
                for key in (A, B):
                    with Image.open(
                        BytesIO(archive.read(f"media/render/{key}.png"))
                    ) as image:
                        self.assertEqual(image.getpixel((0, 0)), (0, 0, 255))
                    self.assertIn(f"media/coverage/{key}.png", archive.namelist())
                    self.assertIn(f"media/brightmaps/{key}.png", archive.namelist())

    def test_exact_runtime_keeps_only_the_requested_keys_and_their_masks(self):
        identity = self.cli("import", self.art, "--key", A)["items"][0]["id"]
        self.cli("import", self.art, "--key", B)
        out = self.root / "exact.zip"
        self.cli("export", out, "--runtime", "--id", identity, "--exact")
        with ZipFile(out) as parent:
            info = json.loads(parent.read("project.json"))
            self.assertEqual(info["scope"], "exact")
            self.assertEqual(list(info["keys"]), [A])
            name = info["keys"][A]["pack"]
            original = entries("revamp-party-01", [A], "red")
            with ZipFile(BytesIO(parent.read("mods/" + name))) as archive:
                self.assertCountEqual(archive.namelist(), original)
                for layer in ("coverage", "brightmaps"):
                    path = f"media/{layer}/{A}.png"
                    self.assertEqual(archive.read(path), original[path])
                with Image.open(
                    BytesIO(archive.read(f"media/render/{A}.png"))
                ) as image:
                    self.assertEqual(image.getpixel((0, 0)), (0, 0, 255))
        png = base64.b64encode(self.art.read_bytes()).decode()
        payload = {"version": 1, "items": [{"key": A, "png": png}]}
        options = {"edition": ["revamp"], "exact": ["1"]}
        result = browser.export(self.root, options, payload, self.root)
        self.assertEqual(result.read_bytes(), out.read_bytes())
        with self.assertRaisesRegex(ValueError, "requires a runtime"):
            self.cli("export", self.root / "bad.zip", "--exact")

    def test_missing_and_modified_objects_fail(self):
        row = self.cli("import", self.art, "--key", A)["items"][0]
        obj = Path(row["path"])
        obj.write_bytes(b"damaged")
        with self.assertRaisesRegex(ValueError, "changed"):
            self.cli("export", self.root / "runtime.zip", "--runtime")
        with self.assertRaisesRegex(ValueError, "Damaged"):
            self.cli("import", self.art)
        obj.unlink()
        with self.assertRaisesRegex(ValueError, "Missing"):
            self.cli("list")
        with (
            project(self.root, edit=False) as store,
            self.assertRaisesRegex(ValueError, "Invalid project"),
        ):
            store.path("../texture.png")

    def test_desktop_passes_project_and_tab_to_native_editor(self):
        with patch.object(desktop.subprocess, "run") as run:
            run.return_value.returncode = 0
            self.assertEqual(desktop.launch(self.art, self.root, "effects"), 0)
            env = run.call_args.kwargs["env"]
            self.assertEqual(env["BOF3_STUDIO_TAB"], "effects")
            self.assertEqual(env["BOF3_MODPACKS_ROOT"], str(self.root))
            self.assertEqual(run.call_args.kwargs["cwd"], desktop.TOOLS)

    def test_imported_link_survives_processing_without_an_edition(self):
        bound = self.cli("import", self.art, "--key", A)["items"][0]
        archive = self.root / "source.zip"
        self.cli("export", archive)
        self.root = self.root / "unprepared"
        opened = self.cli("import-project", archive, "--new")
        draft = opened["draft"]
        processed = self.cli(
            "--project", draft, "process", bound["id"], "bicubic", "--without-textures"
        )["items"][0]
        self.assertEqual((processed["version"], processed["key"]), (2, A))
        with Image.open(processed["path"]) as image:
            self.assertEqual(image.size, (8, 4))
