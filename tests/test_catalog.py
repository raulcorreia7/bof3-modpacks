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


EXPECTED_STARTERS = (
    "01-dropin-cursor-font",
    "02-quick-script-double-exp",
    "03-balance-profile",
    "04-spell-light-and-haptics",
    "05-custom-hud-widget",
    "06-custom-npc-and-event",
)
FORBIDDEN_TEXT_RE = re.compile(r"\u2014|\u2013| \x2d\x2d |/home/|/Users/|C:\\Users\\")


def _check_template_text(path: Path) -> list[str]:
    text = path.read_text(encoding="utf-8")
    hit = FORBIDDEN_TEXT_RE.search(text)
    if hit:
        return [f"{path.name}: forbidden pattern {hit.group(0)!r}"]
    return []


def _check_template_dir(folder: Path, check_policy) -> list[str]:
    errors: list[str] = []
    if not (folder / "mod.toml").is_file():
        return [f"{folder.name}: missing mod.toml"]
    for item in sorted(folder.rglob("*")):
        if not item.is_file():
            continue
        suffix = item.suffix.lower()
        if suffix in {".bin", ".cue", ".iso"} or item.name.lower() == "slus_004.22":
            errors.append(f"{item}: forbidden retail disc file")
        elif suffix == ".luau":
            errors.extend(check_policy(item))
        if suffix in {".md", ".toml", ".luau", ".ion"}:
            errors.extend(_check_template_text(item))
    profile = folder / "profile.toml"
    if profile.is_file():
        import tomllib

        data = tomllib.loads(profile.read_text(encoding="utf-8"))
        if data.get("schema_version") != 1:
            errors.append(f"{profile}: expected schema_version = 1")
    return errors


class ExampleTemplateTests(unittest.TestCase):
    def test_all_starter_templates_pack_validate_and_pass_policy(self) -> None:
        from tools.check_luau import check_policy

        all_dirs = (*EXPECTED_STARTERS, "hello-toast", "clean-profile")
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp)
            for name in all_dirs:
                folder = EXAMPLES / name
                with self.subTest(template=name):
                    self.assertTrue(folder.is_dir())
                    if name in EXPECTED_STARTERS:
                        self.assertTrue((folder / "README.md").is_file())
                    self.assertEqual(_check_template_dir(folder, check_policy), [])
                    pack_directory(folder, out / f"{name}.zip")
            cat = out / "catalog.toml"
            cat.write_text(generate_catalog(out, relative=True), encoding="utf-8")
            self.assertEqual(validate_catalog(cat, packs_dir=out), [])

    def test_cursor_template_png_is_valid_clean_room_2x(self) -> None:
        import struct

        png = (
            EXAMPLES / "01-dropin-cursor-font" / "ui" / "cursor_hand.png"
        ).read_bytes()
        self.assertEqual(png[:8], b"\x89PNG\r\n\x1a\n")
        width, height = struct.unpack(">II", png[16:24])
        self.assertEqual((width, height), (48, 24))


if __name__ == "__main__":
    unittest.main()
