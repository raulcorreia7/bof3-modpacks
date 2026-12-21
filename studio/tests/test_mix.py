"""Portable recipes and disposable launch overlays must resolve identically."""

import hashlib
import json
import tempfile
import unittest
from io import BytesIO
from pathlib import Path
from zipfile import ZipFile

from PIL import Image

from faithful import catalog
from pack_writer import write_pack

from ..build import profile
from ..paths import STUDIO_DIR
from ..project import mix

A, B, C = (f"2x1-{number:016x}" for number in range(3))


def png(mode, size, value):
    data = BytesIO()
    Image.new(mode, size, value).save(data, "PNG")
    return data.getvalue()


def entries(name, keys, color):
    manifest = f'api_version=1\nid="{name}"\n'
    if not keys:
        return {
            "mod.toml": (manifest + 'profile="profile.toml"').encode(),
            "profile.toml": profile("low"),
        }
    result = {"mod.toml": (manifest + "textures=true").encode()}
    for key in keys:
        result[f"media/render/{key}.png"] = png("RGB", (8, 4), color)
        if key == A or color == "red":
            result[f"media/coverage/{key}.png"] = png("L", (8, 4), len(color))
            result[f"media/brightmaps/{key}.png"] = png("L", (2, 1), len(color))
    return result


class MixTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.output = self.root / "output"
        self.recipe = {"version": 1, "edition": "revamp", "profile": "balanced"}
        for edition, color in (("revamp", "red"), ("rework", "blue"), ("hd", "green")):
            packs = self.root / "editions" / edition / "packs"
            packs.mkdir(parents=True)
            for part, keys in [
                ("areas-001-01", [A, B]),
                ("portraits-01", [C]),
                ("balanced", []),
            ]:
                path = packs / f"{edition}-{part}.pk4"
                write_pack(path, entries(path.stem, keys, color))
            catalog(packs, edition)
        self.packs = self.root / "editions/revamp/packs"
        self.area = self.packs / "revamp-areas-001-01.pk4"

    def test_priority_and_sidecars(self):
        recipe = self.recipe | {
            "mix": {"areas": "rework", "areas-001-01": "hd", "portraits": "rework"},
            "textures": {A: "revamp"},
        }
        mix.overlay(self.root, recipe, self.output)
        self.assertEqual(
            sorted(p.name for p in self.output.iterdir()),
            [
                "hd-areas-001-01.pk4",
                "revamp-balanced.pk4",
                "rework-portraits-01.pk4",
            ],
        )
        self.assertTrue(
            (self.output / "revamp-balanced.pk4").samefile(
                self.packs / "revamp-balanced.pk4"
            )
        )
        name = "hd-areas-001-01"
        with ZipFile(self.output / (name + ".pk4")) as archive:
            expected = entries(name, [A], "red") | entries(name, [B], "green")
            self.assertEqual({n: archive.read(n) for n in archive.namelist()}, expected)

    def test_portable_and_deterministic(self):
        recipe = self.recipe | {"groups": ["areas-001"], "textures": {B: "rework"}}
        target = self.root / "mix.zip"
        first = mix.digest(mix.build(self.root, recipe, target))
        self.assertEqual(first, mix.digest(mix.build(self.root, recipe, target)))
        mix.overlay(self.root, recipe, self.output)
        with ZipFile(target) as archive:
            self.assertEqual(json.loads(archive.read("recipe.json")), recipe)
            self.assertIn(b"--mod revamp-balanced", archive.read("README.txt"))
            files = sorted(self.output.iterdir())
            self.assertEqual(len(files), 2)
            for path in files:
                self.assertEqual(path.read_bytes(), archive.read("mods/" + path.name))
                self.assertIn(mix.digest(path).encode(), archive.read("SHA256SUMS.txt"))
            with ZipFile(BytesIO(archive.read("mods/" + self.area.name))) as part:
                self.assertNotIn(f"media/coverage/{B}.png", part.namelist())
                self.assertNotIn(f"media/brightmaps/{B}.png", part.namelist())

    def test_local_edit_replaces_selected_owner(self):
        overrides = self.root / "overrides"
        overrides.mkdir()
        edit = overrides / self.area.name
        write_pack(edit, entries(edit.stem, [A, B], "black"))
        recipe = self.recipe | {"mix": {"areas": "hd"}, "textures": {A: "rework"}}
        mix.overlay(self.root, recipe, self.output, overrides)
        self.assertTrue((self.output / edit.name).samefile(edit))
        self.assertFalse((self.output / "hd-areas-001-01.pk4").exists())
        with self.assertRaises(ValueError):
            mix.overlay(
                self.root,
                self.recipe | {"groups": ["portraits"]},
                self.root / "bad",
                overrides,
            )
        write_pack(edit, entries(edit.stem, [C], "black"))
        with self.assertRaises(ValueError):
            mix.overlay(self.root, recipe, self.root / "bad", overrides)
        self.assertFalse((self.root / "bad").exists())

    def test_invalid_recipe(self):
        for bad in [
            {"version": True},
            {"extra": 1},
            {"edition": ".."},
            {"profile": []},
            {"groups": ["areas", "areas"]},
            {"groups": [["areas"]]},
            {"groups": None},
            {"mix": []},
            {"mix": {"portraits": "../hd"}},
            {"addons": ["script"]},
            {"addons": ["faithful-items", "illustrated-items"]},
            {"media": None},
            {"media": []},
            {"media": {"scores": ["demo"]}},
            {"media": {"score": "/other/pack.pk4"}},
            {"media": {"audio": "xa", "banks": ["bgm"]}},
            {"media": {"audio": "xa", "xa": ["voice", "voice"]}},
            {"media": {"audio": "xa", "xa": ["../movie"]}},
            {"media": {"audio": "banks", "banks": ["../../outside"]}},
            {"media": {"audio": "banks", "banks": [None]}},
            {"media": {"tier": "1080"}},
            {"media": {"movie": "../outside"}},
            {"media": {"character": "clear --pack outside.pk4"}},
            {"media": {"low_pass": True}},
            {"addons": ["illustrated-items"] * 2},
            {"textures": {A: []}},
            {"textures": {"../../": "hd"}},
            {"groups": ["portraits"], "textures": {B: "hd"}},
            {"groups": ["areas"], "mix": {"portraits": "revamp"}},
        ]:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                mix.overlay(self.root, self.recipe | bad, self.output)
        self.assertFalse(self.output.exists())

    def test_integrity_and_symlinks(self):
        backup = self.area.rename(self.root / "backup")
        self.area.symlink_to(backup)
        with self.assertRaises(ValueError):
            mix.overlay(self.root, self.recipe, self.output)
        self.area.unlink()
        self.area.write_bytes(backup.read_bytes() + b"bad")
        target = self.root / "mix.zip"
        target.write_bytes(b"previous")
        with self.assertRaises(ValueError):
            mix.build(self.root, self.recipe, target)
        self.assertEqual(target.read_bytes(), b"previous")

    def test_catalog_conflicts(self):
        path = self.packs / "catalog.json"
        original = path.read_text()
        for fields in ({"file": "../archive.pk4"}, {"textures": [A]}):
            data = json.loads(original)
            data["packs"][-1].update(fields)
            path.write_text(json.dumps(data))
            with self.assertRaises(ValueError):
                mix.overlay(self.root, self.recipe, self.output)

    def test_art_addon_only(self):
        folder = self.root / "addons"
        folder.mkdir()
        path = folder / "illustrated-items.pk4"
        manifest = (STUDIO_DIR / "art") / "illustrated-items.toml"
        artwork = {
            "mod.toml": manifest.read_bytes(),
            "media/items/0/1.png": png("RGBA", (32, 32), "red"),
        }
        write_pack(path, artwork)
        recipe = self.recipe | {"addons": ["illustrated-items"]}
        mix.overlay(self.root, recipe, self.output)
        self.assertTrue((self.output / path.name).samefile(path))
        write_pack(folder / "bad.pk4", artwork | {"scripts/control.luau": b""})
        (folder / "bad.pk4").replace(path)
        with self.assertRaises(ValueError):
            mix.overlay(self.root, recipe, self.root / "bad")

    def test_portable_session_includes_active_media_and_faithful_items(self):
        target = self.root / "mix.zip"
        addon = self.root / "addons/faithful-items.pk4"
        addon.parent.mkdir()
        write_pack(
            addon,
            {
                "mod.toml": ((STUDIO_DIR / "art") / "faithful-items.toml").read_bytes(),
                "media/items/0/1.png": png("RGBA", (32, 32), "white"),
            },
        )
        movie = self.root / "movies/faithful.pk4"
        movie.parent.mkdir()
        write_pack(
            movie,
            {f"media/movies/opening{k}.mpg": b"movie" for k in ("", "-720", "-1440")},
        )
        xa = self.root / "audio/packs/xa/xa-voice-01.pk4"
        xa.parent.mkdir(parents=True)
        write_pack(xa, {"media/xa/pcm16-v1": b"1\n"})
        row = {
            "group": "voice",
            "file": xa.name,
            "bytes": xa.stat().st_size,
            "sha256": mix.digest(xa),
        }
        (xa.parent / "index.json").write_text(
            json.dumps({"version": 1, "packs": [row]})
        )
        banks = self.root / "audio/packs/banks"
        (banks / "by-bank").mkdir(parents=True)
        entries = {}
        for n in (1, 2):
            name = f"bgm_{n}"
            file = f"assets/banks/{name}.vb"
            entry = entries[name] = {
                "changed": 1,
                "pack": f"by-bank/{name}.pk4",
                "archive": "BIN/BGM/TEST.EMI",
                "entry": n,
                "source_sha256": "0" * 64,
                "output_sha256": hashlib.sha256(b"bank").hexdigest(),
                "bytes": 4,
            }
            manifest = f'[[entries]]\narchive="BIN/BGM/TEST.EMI"\nentry={n}\nfile="{file}"\nsha256="{"0" * 64}"\n'
            write_pack(
                banks / entry["pack"],
                {"assets/entries.toml": manifest.encode(), file: b"bank"},
            )
        (banks / "index.json").write_text(
            json.dumps({"version": 1, "banks": entries, "changed_banks": 2})
        )
        recipe = self.recipe | {
            "addons": ["faithful-items"],
            "media": {
                "audio": "xa+banks",
                "xa": ["voice"],
                "banks": ["bgm"],
                "movie": "faithful",
                "tier": "1080",
                "low_pass": "on",
                "character": "warm",
            },
        }
        first = mix.digest(mix.build(self.root, recipe, target))
        self.assertEqual(first, mix.digest(mix.build(self.root, recipe, target)))
        with ZipFile(target) as z:
            self.assertEqual(json.loads(z.read("recipe.json")), recipe)
            readme = z.read("README.txt").decode()
            self.assertNotIn(str(self.root), readme)
            for flag in [
                "--mod faithful-items",
                "--pack media/xa-voice-01.pk4",
                "--pack media/faithful.pk4 --opening-tier 1080",
                "--set qol.skip_logo=false",
                "--asset-pack media/selected-assets.pk4",
                "--set audio.character=warm",
                "--set audio.low_pass=true",
            ]:
                self.assertIn(flag, readme)
            self.assertEqual(readme.count("--asset-pack media/"), 1)
            for file in (
                "mods/faithful-items.pk4",
                "media/faithful.pk4",
                "media/xa-voice-01.pk4",
                "media/selected-assets.pk4",
            ):
                checksum = hashlib.sha256(z.read(file)).hexdigest()
                self.assertIn(f"{checksum}  {file}", z.read("SHA256SUMS.txt").decode())
            with ZipFile(BytesIO(z.read("media/selected-assets.pk4"))) as merged:
                self.assertEqual(len(merged.namelist()), 3)
        movie.symlink_to(movie.rename(self.root / "outside.pk4"))
        with self.assertRaises(ValueError):
            mix.build(self.root, recipe, target)
        self.assertEqual(mix.digest(target), first)
