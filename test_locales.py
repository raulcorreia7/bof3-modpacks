"""Validate complete v1 language catalogs and data-only release archives."""

import re
import tempfile
import tomllib
import unicodedata
import unittest
import zipfile
from pathlib import Path

from build import (
    FONT_LOCALES,
    LOCALES,
    LOCALIZATION,
    LOCALIZATION_FONT,
    LOCALIZATION_FONT_LICENSE,
    ROOT,
    build,
)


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


def glyphs(data: bytes) -> set[int]:
    assert 0 < len(data) <= 256 * 1024
    points = set()
    for line in data.decode("ascii").splitlines():
        if not line or line.startswith("#"):
            continue
        match = re.fullmatch(
            r"([0-9a-fA-F]{4,6}):(?:[0-9a-fA-F]{32}|[0-9a-fA-F]{64})", line
        )
        assert match, line
        point = int(match[1], 16)
        assert point <= 0x10FFFF and not 0xD800 <= point <= 0xDFFF
        assert point not in points, line
        points.add(point)
    return points


class LocalePacks(unittest.TestCase):
    def test_registered_language_ids(self):
        codes = (
            "en",
            "pt-PT",
            "pt-BR",
            "de-DE",
            "fr-FR",
            "it-IT",
            "es-ES",
            "ru-RU",
            "pl-PL",
            "ja-JP",
            "zh-CN",
            "zh-TW",
            "ko-KR",
        )
        self.assertEqual(LOCALES, {f"locale-{code.lower()}": code for code in codes})
        self.assertEqual(
            FONT_LOCALES, {"ja-JP", "zh-CN", "zh-TW", "ko-KR", "ru-RU", "pl-PL"}
        )

    def test_complete_supported_v1_keys(self):
        reference = catalog("en")
        self.assertEqual(len(reference), 337)
        self.assertIn("action.language.label", reference)
        self.assertIn("action.language.help", reference)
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
                    font = locale in FONT_LOCALES
                    expected = {"mod.toml", "README.md", LOCALIZATION}
                    if font:
                        expected.update((LOCALIZATION_FONT, LOCALIZATION_FONT_LICENSE))
                    self.assertIsNone(pack.testzip())
                    self.assertEqual(set(pack.namelist()), expected)
                    manifest = tomllib.loads(pack.read("mod.toml").decode())
                    self.assertEqual(manifest["localization"], LOCALIZATION)
                    self.assertEqual(
                        manifest.get("font"), LOCALIZATION_FONT if font else None
                    )
                    self.assertEqual(manifest["id"], key)
                    self.assertEqual(manifest["api_version"], 1)
                    self.assertLessEqual(len(manifest["description"].encode()), 128)
                    self.assertTrue(
                        all(
                            c.isascii() or "LATIN" in unicodedata.name(c, "")
                            for c in manifest["name"]
                        )
                    )
                    root = ROOT / "locales" / locale
                    self.assertEqual(
                        pack.read(LOCALIZATION),
                        (root / LOCALIZATION).read_bytes(),
                    )
                    if font:
                        bitmap = pack.read(LOCALIZATION_FONT)
                        license_text = pack.read(LOCALIZATION_FONT_LICENSE)
                        self.assertEqual(
                            bitmap, (root / LOCALIZATION_FONT).read_bytes()
                        )
                        self.assertEqual(
                            license_text,
                            (root / LOCALIZATION_FONT_LICENSE).read_bytes(),
                        )
                        self.assertTrue(license_text.decode("utf-8").strip(), locale)
                        required = {
                            ord(c)
                            for text in catalog(locale).values()
                            for c in text
                            if not c.isascii()
                        }
                        missing = sorted(required - glyphs(bitmap))
                        self.assertFalse(missing, f"{locale} missing glyphs: {missing}")


if __name__ == "__main__":
    unittest.main()
