# SPDX-License-Identifier: LicenseRef-MITNC-1.0
"""Tests for optional 60fps opening movie ZIP packaging."""

from __future__ import annotations

import hashlib
import sys
import tempfile
import tomllib
import unittest
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from opening_pack import (
    CatalogEntryMeta,
    OpeningPackSpec,
    build_opening_pack,
    format_catalog_entry,
    main,
)


class OpeningPackTests(unittest.TestCase):
    def test_builds_movie_pack_and_catalog_entry(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            src = root / "opening-1080.mpg"
            src.write_bytes(b"\x00\x00\x01\xb3stub-mpeg1")
            out = root / "opening-60fps.zip"
            path, digest, size_bytes = build_opening_pack({"1080": src}, out)
            self.assertEqual(path, out)
            self.assertEqual(size_bytes, out.stat().st_size)
            self.assertEqual(digest, hashlib.sha256(out.read_bytes()).hexdigest())
            with zipfile.ZipFile(out) as archive:
                self.assertEqual(
                    archive.namelist(),
                    ["media/movies/opening-1080.mpg", "mod.toml"],
                )
                manifest = tomllib.loads(archive.read("mod.toml").decode("utf-8"))
                self.assertEqual(manifest["schema"], 1)
                self.assertEqual(manifest["id"], "opening-60fps")
                self.assertEqual(manifest["category"], "movie")
                self.assertIs(manifest["movie"], True)
            snippet = format_catalog_entry(
                CatalogEntryMeta(
                    spec=OpeningPackSpec(),
                    url="https://github.com/raulcorreia7/bof3-mods/releases/download/opening-60fps/opening-60fps.zip",
                    sha256=digest,
                    size_bytes=size_bytes,
                )
            )
            parsed = tomllib.loads("schema = 1\nversion = 1\n" + snippet)
            entry = parsed["packs"][0]
            self.assertEqual(entry["category"], "movie")
            self.assertIs(entry["restart_required"], True)
            self.assertEqual(entry["sha256"], digest)

    def test_rejects_empty_sources(self) -> None:
        with tempfile.TemporaryDirectory() as folder, self.assertRaises(ValueError):
            build_opening_pack({}, Path(folder) / "empty.zip")

    def test_cli_input_mpg_and_missing_file(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            src = root / "clip.mpg"
            src.write_bytes(b"\x00\x00\x01\xb3stub-mpeg1")
            out = root / "opening-60fps.zip"
            rc = main([str(out), "--input", str(src), "--tier", "720"])
            self.assertEqual(rc, 0)
            with zipfile.ZipFile(out) as archive:
                self.assertEqual(
                    archive.namelist(),
                    ["media/movies/opening-720.mpg", "mod.toml"],
                )
            with self.assertRaises(FileNotFoundError):
                main([str(out), "--input", str(root / "missing.mpg")])


if __name__ == "__main__":
    unittest.main()
