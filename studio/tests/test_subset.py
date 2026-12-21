"""Small independent Enhanced texture archives built from exact draw bindings."""

import json
import os
import tempfile
import unittest
from io import BytesIO
from pathlib import Path
from unittest.mock import patch
from zipfile import ZipFile

from faithful import catalog
from pack_writer import write_pack

from ..project import subset
from .test_mix import A, B, C, entries

RECIPE = {"version": 1, "edition": "revamp", "profile": "balanced"}
ACTOR = "actor:ryu-young"


def index(root, keys, sets):
    path = root / "bindings/index.json"
    path.parent.mkdir(exist_ok=True)
    records = [{"id": i, "name": "Ryu", "keys": indices} for i, indices in sets.items()]
    path.write_text(json.dumps({"version": 1, "keys": keys, "sets": records}))


def edition(root, style, color, parts):
    path = root / "editions" / style / "packs"
    path.mkdir(parents=True)
    for part, keys in parts.items():
        name = f"{style}-{part}"
        write_pack(path / (name + ".pk4"), entries(name, keys, color))
    catalog(path, style)
    return path


def fixture(root):
    index(root, [A, B, C], {ACTOR: [1, 0], "motion:bank-s0#7": [1], "portrait:2": [2]})
    for style, color in [("hd", "green"), ("rework", "blue"), ("revamp", "red")]:
        edition(root, style, color, {"areas-001-01": [A, B], "portraits-01": [C]})


class SubsetTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.out = self.root / "output.zip"

    def test_priority_sidecars_portability_and_determinism(self):
        fixture(self.root)
        recipe = RECIPE | {
            "mix": {"areas": "rework", "areas-001-01": "hd", "portraits": "rework"},
            "textures": {A: "revamp", C: "rework"},
            "addons": ["faithful-items"],
            "media": {"character": "warm"},
        }
        # Unrelated source archives, addons and profiles needn't even exist.
        (self.root / "editions/rework/packs/rework-portraits-01.pk4").unlink()
        subset.build(self.root, ACTOR, recipe, self.out)
        original = self.out.read_bytes()
        self.assertNotIn(str(self.root).encode(), original)
        self.assertNotIn(C.encode(), original)
        with ZipFile(self.out) as archive:
            selected = json.loads(archive.read("selection.json"))
            self.assertEqual(selected["id"], ACTOR)
            keys = selected["keys"]
            self.assertEqual(set(keys), {A, B})
            self.assertEqual(keys[A]["owner"], "revamp-areas-001-01.pk4")
            self.assertEqual(keys[B]["owner"], "hd-areas-001-01.pk4")
            name = "mods/" + keys[A]["pack"]
            self.assertCountEqual(
                archive.namelist(),
                [name, "README.txt", "selection.json", "recipe.json"],
            )
            with ZipFile(BytesIO(archive.read(name))) as mod:
                expected = entries("a", [A], "red") | entries("b", [B], "green")
                self.assertCountEqual(mod.namelist(), expected)
                for member in expected.keys() - {"mod.toml"}:
                    self.assertEqual(mod.read(member), expected[member])
            portable = json.loads(archive.read("recipe.json"))
            self.assertEqual(
                portable, RECIPE | {"groups": ["areas-001-01"], "textures": {B: "hd"}}
            )
        subset.build(self.root, ACTOR, portable, self.out)
        self.assertEqual(self.out.read_bytes(), original)

    def test_selection_and_group_override(self):
        fixture(self.root)
        identifier = "motion:bank-s0#7"
        subset.build(
            self.root, identifier, RECIPE | {"mix": {"areas": "rework"}}, self.out
        )
        with ZipFile(self.out) as archive:
            selected = json.loads(archive.read("selection.json"))
            self.assertEqual(selected["id"], identifier)
            self.assertEqual(list(selected["keys"]), [B])
            self.assertEqual(selected["keys"][B]["owner"], "rework-areas-001-01.pk4")

    def test_exact_keys_without_named_bindings_round_trip(self):
        edition(
            self.root, "revamp", "red", {"areas-001-01": [A, B], "portraits-01": [C]}
        )
        request = {"recipe": RECIPE, "keys": [C, A]}
        subset.from_payload(self.root, json.dumps(request), self.out)
        original = self.out.read_bytes()
        with ZipFile(self.out) as archive:
            path = self.root / "selection.json"
            path.write_bytes(archive.read("selection.json"))
            recipe = json.loads(archive.read("recipe.json"))
            self.assertIn(b"--keys selection.json", archive.read("README.txt"))
        keys = subset._read_keys(path)
        self.assertEqual(keys, [A, C])
        subset.build(self.root, keys, recipe, self.out)
        self.assertEqual(original, self.out.read_bytes())
        for invalid in (
            {"id": ACTOR, "keys": [A]},
            {"id": [A]},
            {"keys": ACTOR},
            {"keys": []},
            {"keys": [A, A]},
            {"keys": [True]},
            {"keys": ["../path"]},
            {"keys": ["2x1-ffffffffffffffff"]},
        ):
            with self.assertRaises(ValueError):
                subset.from_payload(
                    self.root, json.dumps({"recipe": RECIPE} | invalid), self.out
                )
        self.assertEqual(original, self.out.read_bytes())

    def test_replaced_bindings_and_ambiguous_ids(self):
        index(self.root, [A], {ACTOR: [0]})
        self.assertEqual(subset.binding(self.root, ACTOR), {A})
        path = self.root / "bindings/index.json"
        replacement = path.with_suffix(".new")
        replacement.write_bytes(path.read_bytes().replace(A.encode(), B.encode()))
        stamp = path.stat().st_mtime_ns
        os.utime(replacement, ns=(stamp, stamp))
        replacement.replace(path)
        self.assertEqual(subset.binding(self.root, ACTOR), {B})
        data = json.loads(path.read_bytes())
        data["sets"] *= 2
        path.write_text(json.dumps(data))
        with self.assertRaisesRegex(ValueError, "ambiguous"):
            subset.binding(self.root, ACTOR)

    def test_reuse_requires_the_same_catalog_keys_and_archive_bytes(self):
        fixture(self.root)
        path = self.root / "editions/revamp/packs/revamp-areas-001-01.pk4"
        selection = "motion:bank-s0#7"
        with patch.object(
            subset.mix, "verify_pack", wraps=subset.mix.verify_pack
        ) as verify:
            subset.build(self.root, selection, RECIPE, self.out)
            original = self.out.read_bytes()
            subset.build(self.root, selection, RECIPE, self.out)
            self.assertEqual(self.out.read_bytes(), original)
            self.assertEqual(sum(c.args[0] == path for c in verify.call_args_list), 1)

        backup = path.rename(path.with_suffix(".original"))
        path.symlink_to(backup)
        with self.assertRaisesRegex(ValueError, "symbolic link"):
            subset.build(self.root, selection, RECIPE, self.out)
        backup.replace(path)
        content = path.read_bytes()
        path.write_bytes(content[:-1] + bytes([content[-1] ^ 1]))
        with self.assertRaisesRegex(ValueError, "Verification failed"):
            subset.build(self.root, selection, RECIPE, self.out)
        path.write_bytes(content)
        table = path.parent / "catalog.json"
        data = json.loads(table.read_bytes())
        data["packs"][0]["textures"].remove(A)
        table.write_text(json.dumps(data))
        with self.assertRaisesRegex(ValueError, "Verification failed"):
            subset.build(self.root, selection, RECIPE, self.out)
        self.assertEqual(self.out.read_bytes(), original)

    def test_boundaries_and_errors_preserve_prior_output(self):
        fixture(self.root)
        self.out.write_bytes(b"prior")
        for options in ({}, {"textures": {A: "hd"}}):
            with self.assertRaisesRegex(
                subset.ExcludedGroup, "include all groups used by this set"
            ):
                subset.build(
                    self.root,
                    ACTOR,
                    RECIPE | {"groups": ["portraits"]} | options,
                    self.out,
                )
        for override in (
            {"version": True},
            {"profile": "bad"},
            {"extra": 1},
            {"media": {"file": "bad"}},
            {"textures": {A: "invalid"}},
        ):
            with self.assertRaises(ValueError):
                subset.build(self.root, ACTOR, RECIPE | override, self.out)
        for bad in ["../actor", "actor:ryu", True]:
            with self.assertRaises(ValueError):
                subset.build(self.root, bad, RECIPE, self.out)
        (self.root / "editions/revamp/packs/revamp-areas-001-01.pk4").write_bytes(
            b"wrong"
        )
        with self.assertRaises(ValueError):
            subset.build(self.root, ACTOR, RECIPE, self.out)
        for indices in [[], [0, 0], [True], [1], [-1]]:
            index(self.root, [A], {ACTOR: indices})
            with self.assertRaises(ValueError):
                subset.binding(self.root, ACTOR)
        self.assertEqual(self.out.read_bytes(), b"prior")

    def test_split_without_separating_masks(self):
        keys = [f"2x1-{n:016x}" for n in range(342)]
        edition(
            self.root, "revamp", "red", {"party-01": keys[:171], "party-02": keys[171:]}
        )
        index(self.root, keys, {ACTOR: list(range(len(keys)))})
        subset.build(self.root, ACTOR, RECIPE, self.out)
        with ZipFile(self.out) as archive:
            selected = json.loads(archive.read("selection.json"))["keys"]
            self.assertEqual(set(selected), set(keys))
            sizes = []
            for name in sorted({v["pack"] for v in selected.values()}):
                with ZipFile(BytesIO(archive.read("mods/" + name))) as mod:
                    sizes.append(len(mod.namelist()))
                    for key, row in selected.items():
                        if row["pack"] == name:
                            for layer in ("render", "coverage", "brightmaps"):
                                mod.getinfo(f"media/{layer}/{key}.png")
            self.assertEqual(sizes, [1024, 4])
        with patch.object(subset, "PART_BYTES", 3):
            draws = [(key, "owner", {key: b"ab"}) for key in keys[:2]]
            self.assertEqual(len(list(subset.batches(draws))), 2)
