"""Fresh texture builds and offline imports from a self-contained two-layer pack."""

import json
import sys
import tempfile
import unittest
from io import BytesIO
from pathlib import Path
from unittest.mock import Mock, patch
from zipfile import ZipFile

from PIL import Image

from pack_writer import write_pack

from .. import build
from ..project import seed
from ..sources import load_sources
from ..verify import verify_textures
from .test_extend import capture


def png(image):
    stream = BytesIO()
    image.save(stream, format="PNG")
    return stream.getvalue()


class OfflineSeed(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        base = Path(tmp.name)
        self.release = base / "release"
        self.root = base / "workspace"
        self.packs = Path("editions/faithful/packs")
        self.pack = "faithful-party-01"
        source = base / "input"
        (source / "captures").mkdir(parents=True)
        self.capture = capture(source / "captures", 63)
        self.key = self.capture.stem
        self.file = self.key + ".png"
        self.mask = Image.new("L", (32, 32), 128)
        self.mask.putpixel((1, 0), 127)
        self.archive = self.pack + ".pk4"
        (source / "base/packs").mkdir(parents=True)
        write_pack(
            source / "base/packs" / self.archive,
            {
                "mod.toml": f'api_version=1\nid="{self.pack}"\ntextures=true'.encode(),
                f"media/render/{self.file}": png(Image.new("RGB", (32, 32))),
                f"media/brightmaps/{self.file}": png(Image.new("L", (8, 8), 72)),
                f"media/coverage/{self.file}": png(self.mask),
            },
        )
        with (
            patch.object(sys, "argv", ["build", str(source), str(self.release)]),
            patch.dict(sys.modules, {"torch": None, "nodes": None}),
        ):
            build.main()

    def test_explicit_comfy_directory(self):
        checkout = self.release.parent / "comfy"
        nodes = Mock()
        argv = ["build", str(self.release), str(checkout), str(self.root)]
        with (
            patch.object(sys, "argv", argv),
            patch.object(sys, "path", sys.path.copy()),
            patch.dict(sys.modules, {"nodes": nodes}),
            patch.object(build, "build_packs") as process,
        ):
            build.main()
            self.assertEqual(sys.path[0], str(checkout))
            self.assertEqual(process.call_args.args[1], self.root / self.packs)
            self.assertIs(
                process.call_args.args[3], nodes.ImageScaleBy.return_value.upscale
            )

    def test_roundtrip(self):
        maps = self.release / "maps"
        (maps / "area000").mkdir(parents=True)
        (maps / "area000/area000.glb").write_bytes(b"test")
        rows = [{"area": "area000", "packs": [self.archive]}]
        (maps / "index.json").write_text(json.dumps(rows))
        (self.root / "work/t2-prepared").mkdir(parents=True)
        with patch.object(sys, "argv", ["seed", str(self.release), str(self.root)]):
            seed.main()
        root = self.root.rename(self.root.with_name("relocated"))
        verify_textures(root, "faithful", complete=True, pixels=True)
        original = root / "originals" / self.pack / self.file
        with Image.open(original) as image:
            self.assertEqual(image.size, (8, 8))
            self.assertEqual(image.getpixel((0, 0)), (63, 77, 41, 255))
        base = root / self.packs.parent
        with Image.open(base / "upscaled" / self.pack / self.file) as image:
            self.assertEqual(image.getpixel((0, 0)), (63, 77, 41, 255))
            self.assertEqual(image.getpixel((1, 0)), (63, 77, 41, 0))
        self.assertEqual((base / "coverage" / self.file).read_bytes(), png(self.mask))
        self.assertTrue((base / "brightmaps" / self.file).is_file())
        self.assertTrue((root / "work/t2-prepared").is_dir())
        self.assertEqual(json.loads((root / "maps/index.json").read_bytes()), rows)
        local = load_sources(root / "sources.json")[self.key]
        self.assertTrue(local.is_relative_to(root / "work/render"))
        self.assertFalse(local.samefile(self.capture))
        for file in (
            local,
            local.with_suffix(".json"),
            root / self.packs / self.archive,
            root / "maps/area000/area000.glb",
        ):
            source = self.release / file.relative_to(root)
            self.assertEqual(file.read_bytes(), source.read_bytes())
            self.assertFalse(file.samefile(source))
        self.assertFalse(
            load_sources(self.release / "sources.json")[self.key].samefile(self.capture)
        )

    def test_invalid_archive(self):
        with ZipFile(self.release / self.packs / self.archive, "a") as archive:
            archive.writestr("unexpected", b"changed")
        with self.assertRaisesRegex(ValueError, "party-01"):
            seed.seed(self.release, self.root)
        self.assertEqual(list(self.root.iterdir()), [])

    def test_existing_target_and_nested_release(self):
        with self.assertRaisesRegex(ValueError, "separate"):
            seed.seed(self.release, self.release / "test")
        self.root.mkdir()
        (self.root / "sources.json").write_text("{}")
        with self.assertRaises(FileExistsError):
            seed.seed(self.release, self.root)
        self.assertEqual((self.root / "sources.json").read_text(), "{}")

    def test_invalid_map_reference(self):
        (self.release / "map-packs.json").write_text(
            json.dumps([{"area": "area031", "packs": ["absent.pk4"]}])
        )
        with self.assertRaisesRegex(ValueError, "area031"):
            seed.seed(self.release, self.root)
        self.assertEqual(list(self.root.iterdir()), [])

    def test_corrupt_capture(self):
        source = load_sources(self.release / "sources.json")[self.key]
        source.write_bytes(bytes(source.stat().st_size))
        with self.assertRaisesRegex(ValueError, "Capture mismatch"):
            seed.seed(self.release, self.root)
        self.assertEqual(list(self.root.iterdir()), [])

    def test_missing_source(self):
        (self.release / "sources.json").write_text("{}")
        with self.assertRaisesRegex(ValueError, self.key):
            seed.seed(self.release, self.root)
        self.assertEqual(list(self.root.iterdir()), [])

    def test_late_failure_preserves_existing_work(self):
        existing = self.root / "work/t2-prepared"
        existing.mkdir(parents=True)
        rename = Path.rename

        def fail_last(path, target):
            if target == self.root / "sources.json":
                raise OSError("manifest write failure")
            return rename(path, target)

        with (
            patch.object(Path, "rename", fail_last),
            self.assertRaisesRegex(OSError, "manifest"),
        ):
            seed.seed(self.release, self.root)
        self.assertEqual(list(self.root.rglob("*")), [existing.parent, existing])
