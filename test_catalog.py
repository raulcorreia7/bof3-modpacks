"""Check catalog output and rejection of invalid archive metadata."""

import hashlib
import json
import tempfile
import tomllib
import unittest
import zipfile
from pathlib import Path

from catalog import render

TAG = "v0.1.0-rc.1"


class CatalogTest(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)

    def pack(self, pack_id: str, **fields: str) -> Path:
        path = self.directory / f"bof3-{pack_id}.pk4"
        metadata = {
            "id": pack_id,
            "name": "Test pack",
            "description": "A test pack",
            **fields,
        }
        with zipfile.ZipFile(path, "w") as archive:
            manifest = "\n".join(
                f"{key} = {json.dumps(value, ensure_ascii=False)}"
                for key, value in metadata.items()
            )
            archive.writestr("mod.toml", "api_version = 1\n" + manifest + "\n")
        return path

    def test_orders_packs_and_preserves_exact_release_metadata(self) -> None:
        self.pack("z-pack")
        first = self.pack("a-pack", name='Éclair "gold" \\ 🐉', description="é" * 64)
        output = render(self.directory, TAG)
        self.assertEqual(output, render(self.directory, TAG))
        catalog = tomllib.loads(output)
        self.assertEqual(set(catalog), {"version", "packs"})
        self.assertEqual(catalog["version"], 1)
        self.assertEqual([row["id"] for row in catalog["packs"]], ["a-pack", "z-pack"])
        contents = first.read_bytes()
        self.assertEqual(
            catalog["packs"][0],
            {
                "id": "a-pack",
                "name": 'Éclair "gold" \\ 🐉',
                "description": "é" * 64,
                "url": (
                    "https://github.com/raulcorreia7/bof3-mods/releases/download/"
                    f"{TAG}/{first.name}"
                ),
                "sha256": hashlib.sha256(contents).hexdigest(),
                "bytes": len(contents),
            },
        )

    def test_rejects_empty_or_oversized_metadata(self) -> None:
        for field, value in (
            ("name", ""),
            ("description", "é" * 65),
            ("id", "a" * 129),
        ):
            with self.subTest(field=field):
                self.pack("a-pack", **{field: value})
                with self.assertRaisesRegex(ValueError, f"{field} must contain"):
                    render(self.directory, TAG)

    def test_rejects_name_id_mismatch(self) -> None:
        self.pack("a-pack", id="b-pack")
        with self.assertRaisesRegex(ValueError, "matching bof3-<id>"):
            render(self.directory, TAG)

    def test_skips_languages_bundle(self) -> None:
        bundle = self.directory / "languages.pk4"
        with zipfile.ZipFile(bundle, "w") as archive:
            archive.writestr(
                "mod.toml",
                'api_version = 1\nid = "languages"\nname = "Overlay languages"\nlanguages = []\n',
            )
        with self.assertRaisesRegex(ValueError, "no PK4s"):
            render(self.directory, TAG)
        self.pack("a-pack")
        catalog = tomllib.loads(render(self.directory, TAG))
        self.assertEqual([row["id"] for row in catalog["packs"]], ["a-pack"])

    def test_skips_themes_bundle(self) -> None:
        bundle = self.directory / "themes.pk4"
        with zipfile.ZipFile(bundle, "w") as archive:
            archive.writestr(
                "mod.toml",
                'api_version = 1\nid = "themes"\nname = "Overlay themes"\nthemes = []\n',
            )
        self.pack("a-pack")
        catalog = tomllib.loads(render(self.directory, TAG))
        self.assertEqual([row["id"] for row in catalog["packs"]], ["a-pack"])

    def test_rejects_missing_manifest_and_input_packs(self) -> None:
        with self.assertRaisesRegex(ValueError, "no PK4s"):
            render(self.directory, TAG)
        with zipfile.ZipFile(self.directory / "bof3-a-pack.pk4", "w") as archive:
            archive.writestr("README.md", "No manifest")
        with self.assertRaisesRegex(ValueError, "exactly one root mod.toml"):
            render(self.directory, TAG)


if __name__ == "__main__":
    unittest.main()
