# SPDX-License-Identifier: LicenseRef-MITNC-1.0
"""Validate complete v1 language catalogs and data-only release archives."""

import re
import sys
import tempfile
import tomllib
import unicodedata
import unittest
import zipfile
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from build import (
    BUNDLE_DIR,
    BUNDLE_FILE,
    FONT_LOCALES,
    LOCALES,
    LOCALIZATION,
    LOCALIZATION_FONT,
    LOCALIZATION_FONT_LICENSE,
    LOCALIZATION_GAME_DATA,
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


def game_catalog(locale: str) -> dict[str, str]:
    data = (ROOT / "locales" / locale / LOCALIZATION_GAME_DATA).read_bytes()
    assert len(data) <= 512 * 1024
    parsed = tomllib.loads(data.decode("utf-8"))
    assert type(parsed.get("version")) is int and parsed["version"] == 1
    entries: dict[str, str] = {}

    def walk(table: dict[str, object], prefix: str) -> None:
        for key, value in table.items():
            full = f"{prefix}.{key}" if prefix else key
            if isinstance(value, dict):
                walk(value, full)
            else:
                assert isinstance(value, str) and 0 < len(value.encode()) <= 1024
                assert re.fullmatch(r"[a-z0-9._-]{1,128}", full), full
                assert unicodedata.normalize("NFC", value) == value, full
                assert all(ord(c) >= 32 and not 127 <= ord(c) <= 159 for c in value), (
                    full
                )
                assert full not in entries, full
                entries[full] = value

    for section, node in parsed.items():
        if section == "version":
            continue
        assert isinstance(node, dict)
        walk(node, section)
    return entries


def glyphs(data: bytes) -> set[int]:
    assert 0 < len(data) <= 512 * 1024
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
        self.assertEqual(len(reference), 1296)
        self.assertIn("setting.video.scene_preset.choice.diorama", reference)
        self.assertIn("ui.camp.stock", reference)
        self.assertIn("ui.battle.cmd.attack", reference)
        self.assertIn("ui.menu.use", reference)
        self.assertIn("ui.config.speed", reference)
        self.assertIn("ui.menu.header.item", reference)
        self.assertIn("ui.stat.pwr", reference)
        self.assertIn("ui.battle.damage.0", reference)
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
        for tab in ("game", "display", "sound", "controls", "system", "developer"):
            self.assertIn(f"tab.{tab}.label", reference)
            self.assertIn(f"tab.{tab}.help", reference)
        for slot in range(1, 7):
            self.assertIn(f"setting.radial.slot_{slot}.label", reference)
            self.assertIn(f"setting.radial.slot_{slot}.help", reference)

    def test_complete_game_data_keys(self):
        ctrl_re = re.compile(r"\{[^{}]*\}")
        reference = game_catalog("en")
        self.assertEqual(len(reference), 2094)
        self.assertIn("game.save_title.0", reference)
        self.assertIn("game.credits.350", reference)
        self.assertIn("game.shared.field.0.69", reference)
        self.assertIn("game.shared.combat.0.0", reference)
        self.assertIn("game.shared.1.2", reference)
        self.assertTrue(any(k.startswith("game.enemy.") for k in reference))
        self.assertFalse(any(k.startswith("game.dialogue.") for k in reference))
        ref_controls = {k: ctrl_re.findall(v) for k, v in reference.items()}
        for locale in LOCALES.values():
            ui_keys = set(catalog(locale))
            translated = game_catalog(locale)
            self.assertEqual(set(translated), set(reference), locale)
            self.assertTrue(ui_keys.isdisjoint(translated), locale)
            for key, expected in ref_controls.items():
                self.assertEqual(
                    ctrl_re.findall(translated[key]), expected, (locale, key)
                )
        for cjk in ("ja-JP", "zh-CN", "zh-TW", "ko-KR"):
            pts = glyphs((ROOT / "locales" / cjk / LOCALIZATION_FONT).read_bytes())
            for cp in (0x300E, 0x300F, 0xFF01, 0xFF1A):
                self.assertIn(cp, pts, f"{cjk} missing U+{cp:04X}")

    def test_bundled_data_only_archive(self):
        # Bundle layout, source bytes and glyph coverage. The exact release
        # manifest is checked generically in test_packs.py.
        with tempfile.TemporaryDirectory() as folder:
            output = Path(folder)
            build(output, "languages")
            path = output / BUNDLE_FILE
            first = path.read_bytes()
            build(output, "languages")
            self.assertEqual(first, path.read_bytes())
            with zipfile.ZipFile(path) as pack:
                expected = {"mod.toml", "README.md"}
                for locale in LOCALES.values():
                    code = locale.lower()
                    expected.add(f"{BUNDLE_DIR}/{code}.toml")
                    expected.add(f"{BUNDLE_DIR}/{code}/game_data.toml")
                    if locale in FONT_LOCALES:
                        expected.update(
                            (
                                f"{BUNDLE_DIR}/{code}.hex",
                                f"{BUNDLE_DIR}/{code}-font-license.txt",
                            )
                        )
                self.assertIsNone(pack.testzip())
                self.assertEqual(set(pack.namelist()), expected)
                manifest = tomllib.loads(pack.read("mod.toml").decode())
                self.assertEqual(
                    [entry["id"] for entry in manifest["languages"]], sorted(LOCALES)
                )
                for locale in LOCALES.values():
                    code = locale.lower()
                    root = ROOT / "locales" / locale
                    self.assertEqual(
                        pack.read(f"{BUNDLE_DIR}/{code}.toml"),
                        (root / LOCALIZATION).read_bytes(),
                    )
                    self.assertEqual(
                        pack.read(f"{BUNDLE_DIR}/{code}/game_data.toml"),
                        (root / LOCALIZATION_GAME_DATA).read_bytes(),
                    )
                    if locale in FONT_LOCALES:
                        bitmap = pack.read(f"{BUNDLE_DIR}/{code}.hex")
                        self.assertEqual(
                            bitmap, (root / LOCALIZATION_FONT).read_bytes()
                        )
                        self.assertEqual(
                            pack.read(f"{BUNDLE_DIR}/{code}-font-license.txt"),
                            (root / LOCALIZATION_FONT_LICENSE).read_bytes(),
                        )
                        required = {
                            ord(c)
                            for text in (
                                *catalog(locale).values(),
                                *game_catalog(locale).values(),
                            )
                            for c in text
                            if not c.isascii()
                        }
                        missing = sorted(required - glyphs(bitmap))
                        self.assertFalse(missing, f"{locale} missing glyphs: {missing}")


if __name__ == "__main__":
    unittest.main()
