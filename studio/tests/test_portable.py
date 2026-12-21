"""Portable projects must round-trip without access to the exporting machine."""

import base64
import gzip
import json
import tempfile
import unittest
import warnings
from pathlib import Path
from zipfile import ZipFile, ZipInfo

from studio.project.workspace import arguments, execute


class Portable(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()
        self.source = self.root / "森.txt"
        self.source.write_bytes(b"woods")
        self.transfer = self.root / "project.zip"
        self.other = self.root / "other"
        self.other.mkdir()

    def cli(self, *args, root=None):
        return self.catalog(*args, root=root)["items"]

    def catalog(self, *args, root=None):
        return execute(arguments(["--root", str(root or self.root), *map(str, args)]))

    def test_isolated_projects_share_only_immutable_files(self):
        original = self.cli("import", self.source)[0]
        named = self.catalog("new", " April 森 ")
        draft = named["draft"]
        self.assertEqual(named["items"], [])
        self.assertEqual(dict(named["projects"])[draft], "April 森")
        self.assertEqual(self.catalog("--project", "active", "list")["draft"], draft)
        item = self.cli("--project", draft, "import", self.source)[0]
        self.assertEqual(item["path"], original["path"])
        self.assertEqual(self.cli("list"), [original])
        self.assertEqual(self.cli("open", "studio"), [original])
        self.assertEqual(self.cli("--project", "active", "list"), [original])
        self.source.write_bytes(b"fresh")
        changed = self.cli("--project", draft, "replace", item["id"], self.source)[0]
        self.assertEqual(Path(changed["path"]).read_bytes(), b"fresh")
        self.assertEqual(Path(original["path"]).read_bytes(), b"woods")
        self.assertEqual(self.cli("--project", "active", "list"), [original])
        with self.assertRaisesRegex(ValueError, "Unknown project item"):
            self.cli("--project", draft, "remove", original["id"])
        self.assertEqual(self.cli("open", draft), [changed])
        self.assertEqual(self.catalog("--project", "active", "list")["draft"], draft)

    def test_named_archive_opens_as_an_independent_project(self):
        default = self.cli("import", self.source)
        draft = self.catalog("new", "Map assets")["draft"]
        self.cli("--project", draft, "rename", "Forest")
        expected = self.cli("--project", draft, "import", self.source)[0]
        self.source.write_bytes(b"pine")
        self.cli("--project", draft, "replace", expected["id"], self.source)
        archived = self.cli("--project", draft, "remove", expected["id"])
        self.cli("--project", draft, "export", self.transfer, "--include-archived")
        with ZipFile(self.transfer) as bundle:
            self.assertEqual(json.loads(bundle.read("project.json"))["name"], "Forest")
        opened = self.catalog("import-project", self.transfer, "--new")
        other = opened["draft"]
        self.assertNotEqual(other, draft)
        self.assertEqual(dict(opened["projects"])[other], "Forest")
        self.assertEqual(opened["items"], archived)
        self.cli("--project", other, "restore", expected["id"])
        self.cli("--project", other, "rename", "Pine")
        restored = self.cli("--project", other, "revert", expected["id"], 1)[0]
        self.assertEqual(restored["version"], 3)
        self.assertEqual(Path(restored["path"]).read_bytes(), b"woods")
        self.assertEqual(self.cli("--project", draft, "list"), archived)
        self.assertEqual(self.cli("list"), default)
        self.assertEqual(dict(self.catalog("list")["projects"])[other], "Pine")

    def test_bad_project_never_becomes_active(self):
        good = self.catalog("new", "Keep this")
        self.transfer.write_bytes(b"PK broken")
        indexes = self.root / "projects/studio/drafts"
        before = set(indexes.iterdir())
        with self.assertRaises(ValueError):
            self.cli("import-project", self.transfer, "--new")
        for invalid in ("", " ", "\n\r", "x" * 1025, "invalid\nname"):
            with self.assertRaises(ValueError):
                self.cli("new", invalid)
            with self.assertRaises(ValueError):
                self.cli("--project", good["draft"], "rename", invalid)
        with self.assertRaisesRegex(ValueError, "Unknown project"):
            self.cli("open", "../../outside")
        self.assertEqual(self.catalog("--project", "active", "list"), good)
        self.assertEqual(set(indexes.iterdir()), before)

    def test_existing_unregistered_index_remains_the_default(self):
        original = self.cli("import", self.source)
        (self.root / "projects/studio/drafts.sqlite").unlink()
        unnamed = self.catalog("--project", "active", "list")
        self.assertEqual(unnamed["draft"], "studio")
        self.assertEqual(unnamed["items"], original)
        self.catalog("rename", "First project")
        self.assertEqual(self.cli("list"), original)
        self.assertEqual(
            dict(self.catalog("list")["projects"])["studio"], "First project"
        )

    def archive(self):
        item = self.cli("import", self.source)[0]
        self.source.write_bytes(b"wind")
        self.cli("replace", item["id"], self.source)
        self.cli("revert", item["id"], 1)
        self.cli("export", self.transfer)
        return item["id"]

    def test_revision_lineage_and_duplicate_import(self):
        identity = self.archive()
        self.source.unlink()
        items = self.cli("import-project", self.transfer, root=self.other)
        item = items[0]
        self.assertEqual(
            (item["id"], item["versions"], item["name"]), (identity, 3, "森.txt")
        )
        self.assertEqual(Path(item["source"]).read_bytes(), b"woods")
        self.assertEqual(Path(item["path"]).read_bytes(), b"woods")
        backup = self.root / "back.zip"
        self.cli("export", backup, root=self.other)
        self.assertEqual(backup.read_bytes(), self.transfer.read_bytes())
        with ZipFile(backup) as z:
            self.assertEqual(len(z.namelist()), 3)
            manifest = z.read("project.json").decode()
            self.assertNotIn(str(self.root), manifest)
            self.assertEqual(
                [v["input"] for v in json.loads(manifest)["items"][0]["versions"]],
                [1, 2, 1],
            )
        copies = self.cli("import-project", self.transfer, root=self.other)
        self.assertEqual(len({i["id"] for i in copies}), 2)
        self.assertEqual(copies[0], item)

    def test_legacy_browser_backup(self):
        path = self.root / "old.bof3.json.gz"
        rev = {
            "name": "fire.png",
            "note": "Edited locally",
            "type": "image/png",
            "at": 123,
            "body": base64.b64encode(b"payload").decode(),
        }
        asset = {
            "name": "flame.png",
            "key": "40x48-570d1eb6246e8e6c",
            "archived": True,
            "revisions": [rev],
        }
        data = {"version": 1, "name": "Campfire", "files": [asset]}
        path.write_bytes(gzip.compress(json.dumps(data).encode()))
        imported = self.cli("import-project", path)[0]
        self.assertTrue(imported["removed"])
        self.assertEqual(imported["key"], asset["key"])
        self.assertEqual(Path(imported["path"]).read_bytes(), b"payload")
        self.cli("export", self.transfer, "--include-archived")
        with ZipFile(self.transfer) as bundle:
            manifest = json.loads(bundle.read("project.json"))
            item = manifest["items"][0]
            self.assertTrue(item["archived"])
            self.assertEqual(manifest["name"], "Campfire")
            self.assertEqual(item["versions"][0]["note"], rev["note"])
        self.assertTrue(
            self.cli("import-project", self.transfer, root=self.other)[0]["removed"]
        )

    def test_bad_zip_does_not_change_objects_or_database(self):
        self.archive()
        existing = self.cli("import", self.source, root=self.other)
        folder = self.other / "projects/studio/objects"
        baseline = set(folder.iterdir())
        with ZipFile(self.transfer) as z:
            entries = [(k, z.read(k)) for k in z.namelist()]
        manifest = json.loads(entries[-1][1])
        rows = manifest["items"][0]["versions"]
        rows[-1]["input"] = 4
        wrong = entries[:-1] + [("project.json", json.dumps(manifest).encode())]
        duplicate = entries + [entries[0]]
        corrupted = [*entries[:1], (entries[1][0], b"bad!"), *entries[2:]]
        link = ZipInfo(entries[0][0])
        link.external_attr = 0o120777 << 16
        for label, records in {
            "missing": entries[1:],
            "duplicate": duplicate,
            "bad hash": corrupted,
            "bad parent": wrong,
            "link": [(link, entries[0][1]), *entries[1:]],
            "traversal": entries + [("../outside", b"bad")],
            "runtime": [("project.json", b'{"version":1,"owners":{}}')],
            "duplicate metadata": [
                ("project.json", b'{"version":1,"items":[],"items":[]}')
            ],
        }.items():
            with self.subTest(case=label):
                path = self.root / "bad.zip"
                with warnings.catch_warnings(), ZipFile(path, "w") as bundle:
                    warnings.simplefilter("ignore", UserWarning)
                    for key, data in records:
                        bundle.writestr(key, data)
                with self.assertRaises(ValueError):
                    self.cli("import-project", path, root=self.other)
                self.assertEqual(self.cli("list", root=self.other), existing)
                self.assertEqual(set(folder.iterdir()), baseline)
                self.assertFalse((self.root / "outside").exists())
