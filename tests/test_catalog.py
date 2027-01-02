# SPDX-License-Identifier: LicenseRef-MITNC-1.0
"""Tests for transport-agnostic catalog tooling and example mods."""

from __future__ import annotations

import re
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from catalog import (
    generate_catalog,
    is_valid_catalog_url,
    pack_directory,
    validate_catalog,
)

EXAMPLES = ROOT / "examples"


class CatalogToolingTests(unittest.TestCase):
    def test_url_policy(self) -> None:
        self.assertTrue(is_valid_catalog_url("https://mods.example.org/bof3/demo.pk4"))
        self.assertTrue(
            is_valid_catalog_url("sftp://alice@mods.example.org/bof3/demo.pk4")
        )
        self.assertTrue(is_valid_catalog_url("file:///tmp/bof3/demo.pk4"))
        self.assertTrue(is_valid_catalog_url("http://127.0.0.1:8080/demo.pk4"))
        self.assertTrue(is_valid_catalog_url("packs/demo.pk4"))
        self.assertFalse(is_valid_catalog_url("http://mods.example.org/demo.pk4"))
        self.assertFalse(
            is_valid_catalog_url("sftp://alice:secret@mods.example.org/demo.pk4")
        )
        self.assertFalse(is_valid_catalog_url("file:///tmp/../secret.pk4"))
        self.assertFalse(
            is_valid_catalog_url("https://mods.example.org/%2e%2e/demo.pk4")
        )

    def test_pack_generate_and_validate_examples(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder)
            pack_directory(EXAMPLES / "hello-toast", out / "hello-toast.pk4")
            pack_directory(EXAMPLES / "clean-profile", out / "clean-profile.pk4")

            # Relative / local disk catalog
            rel_text = generate_catalog(out, relative=True)
            rel_path = out / "catalog.toml"
            rel_path.write_text(rel_text, encoding="utf-8")
            self.assertEqual(validate_catalog(rel_path, packs_dir=out), [])

            # Remote HTTPS, SFTP, file:// catalogs
            for base in (
                "https://mods.example.org/bof3/",
                "https://github.com/example/repo/releases/download/v1.0.0/",
                "sftp://alice@mods.example.org/bof3/",
                "file:///srv/bof3/",
            ):
                text = generate_catalog(out, base_url=base)
                path = out / "remote.toml"
                path.write_text(text, encoding="utf-8")
                self.assertEqual(validate_catalog(path), [], base)

            # Reject tampered digest
            bad = out / "bad.toml"
            bad_text = re.sub(
                r'sha256 = "[0-9a-f]{64}"', f'sha256 = "{"0" * 64}"', rel_text, count=1
            )
            bad.write_text(bad_text, encoding="utf-8")
            self.assertTrue(validate_catalog(bad, packs_dir=out))

    def test_default_enabled_propagates_and_validates(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            src = root / "bright-demo"
            src.mkdir()
            (src / "mod.toml").write_text(
                'schema = 1\nid = "bright-demo"\nname = "Bright Demo"\n'
                'version = "1.0.0"\ncategory = "brightmaps"\ndefault_enabled = true\n',
                encoding="utf-8",
            )
            out = root / "dist"
            pack_directory(src, out / "bright-demo.pk4")
            text = generate_catalog(out, relative=True)
            self.assertIn("default_enabled = true\n", text)
            cat = out / "catalog.toml"
            cat.write_text(text, encoding="utf-8")
            self.assertEqual(validate_catalog(cat, packs_dir=out), [])

            bad = out / "bad.toml"
            bad.write_text(
                text.replace("default_enabled = true", 'default_enabled = "yes"'),
                encoding="utf-8",
            )
            self.assertTrue(validate_catalog(bad, packs_dir=out))


class CatalogZipPrimaryTests(unittest.TestCase):
    def test_url_policy_and_mixed_zip_pk4_catalog(self) -> None:
        self.assertEqual(
            [
                is_valid_catalog_url("https://mods.example.org/bof3/demo.zip"),
                is_valid_catalog_url("sftp://alice@mods.example.org/bof3/demo.zip"),
                is_valid_catalog_url("file:///tmp/bof3/demo.zip"),
                is_valid_catalog_url("http://127.0.0.1:8080/demo.zip"),
                is_valid_catalog_url("packs/demo.zip"),
                is_valid_catalog_url("http://mods.example.org/demo.zip"),
                is_valid_catalog_url("file:///tmp/../secret.zip"),
            ],
            [True, True, True, True, True, False, False],
        )
        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder)
            pack_directory(EXAMPLES / "hello-toast", out / "hello-toast.zip")
            pack_directory(EXAMPLES / "clean-profile", out / "clean-profile.pk4")
            rel_text = generate_catalog(out, relative=True)
            self.assertIn('url = "hello-toast.zip"\n', rel_text)
            self.assertIn('url = "clean-profile.pk4"\n', rel_text)
            rel_path = out / "catalog.toml"
            rel_path.write_text(rel_text, encoding="utf-8")
            self.assertEqual(validate_catalog(rel_path, packs_dir=out), [])


if __name__ == "__main__":
    unittest.main()
