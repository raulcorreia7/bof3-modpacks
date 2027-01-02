# SPDX-License-Identifier: LicenseRef-MITNC-1.0
"""Prove active packs own separate axes and every subset composes without collisions."""

from __future__ import annotations

import itertools
import sys
import tomllib
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

import build

ACTIVE_PACKS = {
    "brightmaps": {
        "axis": "lighting",
        "category": "brightmaps",
        "tags": ("lighting", "emissive", "materials"),
        "conflicts": (),
        "default_enabled": True,
    },
    "languages": {
        "axis": "language",
        "category": "language",
        "tags": ("localization", "fonts", "text"),
        "conflicts": (),
        "default_enabled": False,
    },
    "opening-60fps": {
        "axis": "movie",
        "category": "movie",
        "tags": ("movie", "video", "optional"),
        "conflicts": (),
        "default_enabled": False,
    },
    "widescreen-hud": {
        "axis": "ui",
        "category": "ui",
        "tags": ("ui", "hud", "layout"),
        "conflicts": (),
        "default_enabled": True,
    },
}
RETIRED_IDS = (
    "battle-chain",
    "elite-affixes",
    "field-triage",
    "master-guard",
    "modern-atmosphere",
    "second-wind",
    "seeded-remix",
    "shared-training",
    "tactical-hard",
    "themes",
    "haptic-feedback",
)


def _toml(entries: dict[str, bytes], name: str) -> dict:
    return tomllib.loads(entries[name].decode("utf-8"))


def _entries(key: str) -> dict[str, bytes]:
    if key in build.PACKS:
        return build.language_entries(key)
    if key in build.DATA_PACKS:
        return build.data_entries(key)
    return {}


class PackCompositionTest(unittest.TestCase):
    def test_active_metadata_is_orthogonal_and_explicit(self) -> None:
        self.assertEqual(
            set(ACTIVE_PACKS),
            set(build.PACKS) | set(build.DATA_PACKS) | {"opening-60fps"},
        )
        self.assertEqual(len({meta["axis"] for meta in ACTIVE_PACKS.values()}), 4)
        self.assertEqual(len({meta["category"] for meta in ACTIVE_PACKS.values()}), 4)
        for pack_id, meta in ACTIVE_PACKS.items():
            self.assertTrue(meta["tags"])
            self.assertEqual(len(meta["tags"]), len(set(meta["tags"])))
            self.assertFalse(meta["conflicts"])
            self.assertNotIn(pack_id, RETIRED_IDS)

    def test_every_active_subset_has_zero_id_key_or_rule_collisions(self) -> None:
        entries = {key: _entries(key) for key in ACTIVE_PACKS}
        pack_ids = sorted(ACTIVE_PACKS)
        for size in range(len(pack_ids) + 1):
            for subset in itertools.combinations(pack_ids, size):
                with self.subTest(subset=subset):
                    self._assert_subset_composes(subset, entries)

    def test_retired_packs_stay_out_of_active_sources_and_index(self) -> None:
        docs = (ROOT / "docs" / "mods.md").read_text(encoding="utf-8")
        for retired in RETIRED_IDS:
            self.assertNotIn(retired, docs)
            self.assertFalse((ROOT / "packs" / retired).exists())

    def _check_brightmaps_contents(
        self,
        files: dict[str, bytes],
        rule_ids: set[str],
        area_ids: set[str],
        reflection_ids: set[str],
        weather_ids: set[str],
        category_ids: set[str],
    ) -> None:
        index = _toml(files, "brightmaps.toml")
        self.assertEqual(index["schema"], 1)
        mapping = _toml(files, "mapping.toml")
        self.assertEqual(mapping["schema"], 1)
        local_rules: set[str] = set()
        for ref in index["rule_files"]:
            self.assertIn(ref["file"], files)
            for rule in _toml(files, ref["file"])["rules"]:
                self.assertNotIn(rule["id"], rule_ids)
                rule_ids.add(rule["id"])
                local_rules.add(rule["id"])
                for lo, hi in rule["hue_ranges"]:
                    self.assertLessEqual(lo, hi)
        for area in mapping["areas"]:
            self.assertNotIn(area["id"], area_ids)
            area_ids.add(area["id"])
            self.assertLessEqual(set(area["brightmap_rules"]), local_rules)
        for group, seen in (
            ("reflection_zones", reflection_ids),
            ("weather_particles", weather_ids),
            ("categories", category_ids),
        ):
            for item in mapping[group]:
                self.assertNotIn(item["id"], seen)
                seen.add(item["id"])

    def _check_hud_contents(
        self,
        files: dict[str, bytes],
        profile_keys: set[str],
        theme_ui_keys: set[str],
    ) -> None:
        layout = _toml(files, "hud_layout.toml")
        self.assertEqual(layout["schema"], 1)
        for profile in layout["profiles"]:
            self.assertNotIn(profile, profile_keys)
            profile_keys.add(profile)
        theme = _toml(files, "theme.toml")
        self.assertEqual(theme["schema"], 1)
        for ui_key in theme["ui"]:
            self.assertNotIn(ui_key, theme_ui_keys)
            theme_ui_keys.add(ui_key)

    def _assert_subset_composes(
        self, subset: tuple[str, ...], entries: dict[str, dict[str, bytes]]
    ) -> None:
        pack_ids: list[str] = []
        archive_paths: set[str] = set()
        language_ids: set[str] = set()
        rule_ids: set[str] = set()
        area_ids: set[str] = set()
        reflection_ids: set[str] = set()
        weather_ids: set[str] = set()
        category_ids: set[str] = set()
        profile_keys: set[str] = set()
        theme_ui_keys: set[str] = set()

        for key in subset:
            meta = ACTIVE_PACKS[key]
            files = entries[key]
            for path in files:
                if path in ("mod.toml", "README.md"):
                    continue
                self.assertNotIn(path, archive_paths, f"duplicate archive path {path}")
                archive_paths.add(path)
            if not files:
                continue
            manifest = _toml(files, "mod.toml")
            self.assertEqual(manifest["schema"], 1)
            self.assertEqual(manifest["id"], key)
            self.assertEqual(manifest["category"], meta["category"])
            self.assertEqual(
                manifest.get("default_enabled", False), meta["default_enabled"]
            )
            pack_ids.append(manifest["id"])
            for language in manifest.get("languages", ()):
                self.assertNotIn(language["id"], language_ids)
                language_ids.add(language["id"])
            if "brightmaps.toml" in files:
                self._check_brightmaps_contents(
                    files, rule_ids, area_ids, reflection_ids, weather_ids, category_ids
                )
            if "hud_layout.toml" in files:
                self._check_hud_contents(files, profile_keys, theme_ui_keys)

        self.assertEqual(len(pack_ids), len(set(pack_ids)))
        for key in subset:
            for conflict in ACTIVE_PACKS[key]["conflicts"]:
                self.assertNotIn(conflict, subset)


class UniformManifestCompositionTest(unittest.TestCase):
    def test_all_four_packs_share_uniform_core_manifest_and_disjoint_payloads(
        self,
    ) -> None:
        import tempfile
        import zipfile

        from opening_pack import build_opening_pack

        required_keys = {
            "schema",
            "id",
            "name",
            "version",
            "author",
            "category",
            "description",
        }
        payload_sets: dict[str, set[str]] = {}
        for key in (*build.PACKS, *build.DATA_PACKS):
            files = _entries(key)
            manifest = _toml(files, "mod.toml")
            self.assertTrue(required_keys <= set(manifest), key)
            self.assertEqual(manifest["author"], "BOF3")
            payload_sets[key] = {p for p in files if p not in ("mod.toml", "README.md")}

        with tempfile.TemporaryDirectory() as tmp:
            stub = Path(tmp) / "opening-1080.mpg"
            stub.write_bytes(b"\x00\x00\x01\xb3stub")
            out = Path(tmp) / "opening-60fps.zip"
            build_opening_pack({"1080": stub}, out)
            with zipfile.ZipFile(out) as archive:
                manifest = tomllib.loads(archive.read("mod.toml").decode("utf-8"))
                self.assertTrue(required_keys <= set(manifest))
                self.assertEqual(manifest["author"], "BOF3")
                payload_sets["opening-60fps"] = {
                    p for p in archive.namelist() if p not in ("mod.toml", "README.md")
                }

        seen: set[str] = set()
        for pack_id, paths in payload_sets.items():
            self.assertTrue(paths, pack_id)
            self.assertTrue(seen.isdisjoint(paths), f"overlap in {pack_id}")
            seen.update(paths)


if __name__ == "__main__":
    unittest.main()
