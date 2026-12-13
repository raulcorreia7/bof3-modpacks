"""Validate complete v1 language catalogs and data-only release archives."""

import re
import tempfile
import tomllib
import unicodedata
import unittest
import zipfile
from pathlib import Path

from build import LOCALES, LOCALIZATION, ROOT, build


def catalog(locale: str) -> dict[str, str]:
    data = (ROOT / "locales" / locale / LOCALIZATION).read_bytes()
    assert len(data) <= 256 * 1024
    parsed = tomllib.loads(data.decode("utf-8"))
    assert set(parsed) == {"version", "strings"}
    assert type(parsed["version"]) is int and parsed["version"] == 1
    entries = parsed["strings"]
    for key, text in entries.items():
        assert re.fullmatch(r"[a-z0-9._-]{1,128}", key)
        assert isinstance(text, str) and 0 < len(text.encode()) <= 1024
        assert unicodedata.normalize("NFC", text) == text
        assert all(ord(c) >= 32 and not 127 <= ord(c) <= 159 for c in text)
    return entries


class LocalePacks(unittest.TestCase):
    def test_complete_supported_v1_keys(self):
        reference = catalog("en")
        self.assertEqual(len(reference), 305)
        for locale in LOCALES.values():
            translated = catalog(locale)
            self.assertEqual(set(translated), set(reference))
            for key, english in reference.items():
                # Preserve CLI flags, section names and underscored config tokens.
                tokens = re.findall(
                    r"--[a-z-]+|\[[a-z]+\]|\b[a-z0-9]+(?:_[a-z0-9]+)+\b", english
                )
                for token in tokens:
                    self.assertIn(token, translated[key], key)
        self.assertEqual(reference["title.settings"], "Settings")
        self.assertEqual(catalog("pt-PT")["title.settings"], "Definições")
        for tab in ("game", "display", "sound", "controls", "developer"):
            self.assertIn(f"tab.{tab}.label", reference)
            self.assertIn(f"tab.{tab}.help", reference)
        for slot in range(1, 7):
            self.assertIn(f"setting.radial.slot_{slot}.label", reference)
            self.assertIn(f"setting.radial.slot_{slot}.help", reference)

    def test_selectable_data_only_archives(self):
        with tempfile.TemporaryDirectory() as folder:
            output = Path(folder)
            for key, locale in LOCALES.items():
                # Locale packs build independently of the script interpreter.
                build(Path("does-not-exist"), output, key)
                path = output / f"bof3-{key}.pk4"
                first = path.read_bytes()
                build(Path("does-not-exist"), output, key)
                self.assertEqual(first, path.read_bytes())
                with zipfile.ZipFile(path) as pack:
                    self.assertIsNone(pack.testzip())
                    self.assertEqual(
                        set(pack.namelist()), {"mod.toml", "README.md", LOCALIZATION}
                    )
                    manifest = tomllib.loads(pack.read("mod.toml").decode())
                    self.assertEqual(manifest["localization"], LOCALIZATION)
                    self.assertEqual(manifest["id"], key)
                    self.assertEqual(manifest["api_version"], 1)
                    self.assertLessEqual(len(manifest["description"].encode()), 128)
                    self.assertEqual(
                        pack.read(LOCALIZATION),
                        (ROOT / "locales" / locale / LOCALIZATION).read_bytes(),
                    )


if __name__ == "__main__":
    unittest.main()
