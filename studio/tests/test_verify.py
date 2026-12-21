"""Small self-contained projects exercising complete and partial verification."""

import json
import tempfile
import unittest
import zlib
from pathlib import Path

from faithful import catalog
from pack_writer import write_pack
from texture_pack import chunk, write_rgb_png

from ..build import PROFILES, profile
from ..styles import EDITIONS, edition_root
from ..verify import verify_editions


class Verify(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.key = "1x1-1234567890abcdef"
        original = self.root / "originals/faithful-party-01"
        original.mkdir(parents=True)
        row = {"id": self.key, "pack": original.name, "width": 1, "height": 1}
        (original.parent / "textures.json").write_text(json.dumps([row]))
        self.source = original / f"{self.key}.png"
        write_rgb_png(self.source, 1, 1, bytes(3))
        self.add_edition("faithful")

    def add_edition(self, edition, group="party", motion="standard"):
        base = edition_root(self.root, edition)
        packs = base / "packs"
        packs.mkdir(parents=True)
        name = f"{edition}-{group}-01"
        preview = base / "upscaled" / name / self.source.name
        preview.parent.mkdir(parents=True)
        write_rgb_png(preview, 4, 4, bytes(48))
        write_pack(
            packs / f"{name}.pk4",
            {
                "mod.toml": f'api_version=1\nid="{name}"\ntextures=true'.encode(),
                f"media/render/{self.source.name}": preview.read_bytes(),
            },
        )
        for suffix, quality in PROFILES.items():
            settings = profile(quality)
            if edition != "faithful":
                settings = settings.replace(
                    b"[display.rendering]",
                    f'[display.rendering]\nprecise_geometry=true\nmotion_interpolation="{motion}"'.encode(),
                )
            name = f"{edition}-{suffix}"
            write_pack(
                packs / f"{name}.pk4",
                {
                    "mod.toml": f'api_version=1\nid="{name}"\nprofile="profile.toml"'.encode(),
                    "profile.toml": settings,
                },
            )
        catalog(packs, edition)

    def test_partial_and_complete(self):
        verify_editions(self.root)
        with self.assertRaisesRegex(ValueError, "missing or unexpected"):
            verify_editions(self.root, complete=True)
        for edition in EDITIONS[1:]:
            self.add_edition(edition)
        verify_editions(self.root, complete=True)
        edition_root(self.root, "obsolete").mkdir()
        with self.assertRaisesRegex(ValueError, "obsolete"):
            verify_editions(self.root, complete=True)

    def test_ownership_change(self):
        self.add_edition("hd", group="menu")
        with self.assertRaisesRegex(ValueError, self.key):
            verify_editions(self.root)

    def test_wrong_profile(self):
        for edition in EDITIONS[1:]:
            self.add_edition(edition, motion="smooth")
        with self.assertRaisesRegex(ValueError, "display profiles"):
            verify_editions(self.root, complete=True)

    def test_preview_geometry(self):
        preview = next(edition_root(self.root, "faithful").rglob("*.png"))
        preview.write_bytes(self.source.read_bytes())
        with self.assertRaisesRegex(ValueError, "upscaled"):
            verify_editions(self.root)

    def test_corrupt_original(self):
        data = bytearray(self.source.read_bytes())
        data[30] ^= 1
        self.source.write_bytes(data)
        with self.assertRaisesRegex(ValueError, "originals"):
            verify_editions(self.root)

    def test_pixel_audit_rejects_non_numeric_dimensions(self):
        manifest = self.root / "originals/textures.json"
        row = json.loads(manifest.read_text())[0]
        manifest.write_text(json.dumps([{**row, "width": "1"}]))
        with self.assertRaisesRegex(ValueError, self.key):
            verify_editions(self.root, pixels=True)

    def test_multiple_chunks_and_rgb_transparency_use_the_png_reader(self):
        preview = next(edition_root(self.root, "faithful").rglob("*.png"))
        raw = preview.read_bytes()
        header, payload, end = raw[:33], raw[41:-16], raw[-12:]
        split = chunk(b"IDAT", payload[:5]) + chunk(b"IDAT", payload[5:])
        preview.write_bytes(header + split + end)
        verify_editions(self.root, pixels=True)
        preview.write_bytes(header + chunk(b"tRNS", bytes(6)) + split + end)
        with self.assertRaisesRegex(ValueError, "preview alpha"):
            verify_editions(self.root, pixels=True)

    def test_valid_crc_cannot_hide_invalid_png_filter(self):
        preview = next(edition_root(self.root, "faithful").rglob("*.png"))
        raw = preview.read_bytes()
        compressed = zlib.compress((bytes([5]) + bytes(12)) * 4)
        preview.write_bytes(raw[:33] + chunk(b"IDAT", compressed) + raw[-12:])
        with self.assertRaises((ValueError, OSError)):
            verify_editions(self.root, pixels=True)

    def test_orphan_coverage(self):
        folder = edition_root(self.root, "faithful") / "coverage"
        folder.mkdir()
        (folder / "1x1-1111111111111111.png").write_bytes(self.source.read_bytes())
        with self.assertRaisesRegex(ValueError, "coverage"):
            verify_editions(self.root)

    def repack(self, extra):
        from zipfile import ZipFile

        packs = edition_root(self.root, "faithful") / "packs"
        archive = packs / "faithful-party-01.pk4"
        with ZipFile(archive) as source:
            entries = {name: source.read(name) for name in source.namelist()}
        write_pack(archive, entries | extra)
        catalog(packs, "faithful")

    def test_pixel_comparison_includes_hidden_rgb_and_native_alpha(self):
        from PIL import Image

        base = edition_root(self.root, "faithful")
        preview = next(base.rglob("*.png"))
        Image.new("RGBA", (1, 1), (0, 0, 0, 0)).save(self.source)
        Image.new("RGBA", (4, 4), (0, 0, 0, 0)).save(preview, compress_level=0)
        verify_editions(self.root, pixels=True, jobs=2)
        Image.new("RGBA", (4, 4), (0, 1, 0, 0)).save(preview)
        verify_editions(self.root)
        with self.assertRaisesRegex(ValueError, "preview RGB"):
            verify_editions(self.root, pixels=True)
        Image.new("RGBA", (4, 4), (0, 0, 0, 255)).save(preview)
        with self.assertRaisesRegex(ValueError, "preview alpha"):
            verify_editions(self.root, pixels=True)

    def test_recompressed_preview_and_thresholded_coverage(self):
        from PIL import Image

        base = edition_root(self.root, "faithful")
        preview = next(base.rglob("*.png"))
        mask = base / "coverage" / self.source.name
        mask.parent.mkdir()
        coverage = Image.new("L", (4, 4), 127)
        coverage.putpixel((0, 1), 128)
        coverage.save(mask)
        correct = Image.new("RGBA", (4, 4), (1, 2, 3, 0))
        correct.putpixel((0, 1), (1, 2, 3, 255))
        correct.save(preview, compress_level=0)
        render = preview.read_bytes()
        self.repack(
            {
                f"media/coverage/{mask.name}": mask.read_bytes(),
                f"media/render/{mask.name}": render,
            }
        )
        verify_editions(self.root, pixels=True)
        correct.save(preview, compress_level=9)
        self.assertNotEqual(render, preview.read_bytes())
        verify_editions(self.root, pixels=True)
        correct.putpixel((0, 1), (1, 2, 3, 128))
        correct.save(preview)
        with self.assertRaisesRegex(ValueError, "preview alpha"):
            verify_editions(self.root, pixels=True)

    def test_hardlinked_preview_still_checks_each_source(self):
        from PIL import Image

        base = edition_root(self.root, "faithful")
        preview = next(base.rglob("*.png"))
        Image.new("RGBA", (1, 1), "black").save(self.source)
        Image.new("RGBA", (4, 4), "black").save(preview)
        key = "1x1-1010101010101010"
        alias = preview.with_name(key + ".png")
        alias.hardlink_to(preview)
        source = self.source.with_name(alias.name)
        Image.new("RGBA", (1, 1), (0, 0, 0, 0)).save(source)
        index = self.root / "originals/textures.json"
        records = json.loads(index.read_text())
        index.write_text(json.dumps([*records, {**records[0], "id": key}]))
        self.repack({f"media/render/{alias.name}": alias.read_bytes()})
        with self.assertRaisesRegex(ValueError, key):
            verify_editions(self.root, pixels=True)
        Image.new("RGBA", (1, 1), "black").save(source)
        verify_editions(self.root, pixels=True)
        mask = base / "coverage" / alias.name
        mask.parent.mkdir()
        Image.new("L", (4, 4), 0).save(mask)
        self.repack({f"media/coverage/{alias.name}": mask.read_bytes()})
        with self.assertRaisesRegex(ValueError, key):
            verify_editions(self.root, pixels=True)

    def test_original_crc_is_verified_even_with_coverage(self):
        from PIL import Image

        mask = edition_root(self.root, "faithful") / "coverage" / self.source.name
        mask.parent.mkdir()
        Image.new("L", (4, 4), 255).save(mask)
        self.repack({f"media/coverage/{mask.name}": mask.read_bytes()})
        verify_editions(self.root, pixels=True)
        raw = bytearray(self.source.read_bytes())
        raw[30] ^= 1
        self.source.write_bytes(raw)
        with self.assertRaisesRegex(ValueError, "originals"):
            verify_editions(self.root, pixels=True)

    def test_brightmaps_match_owner_and_local_bytes(self):
        from PIL import Image

        base = edition_root(self.root, "faithful")
        mask = base / "brightmaps" / self.source.name
        mask.parent.mkdir()
        image = Image.new("L", (1, 1), 127)
        image.save(mask, compress_level=0)
        raw = mask.read_bytes()
        with self.assertRaisesRegex(ValueError, "brightmaps"):
            verify_editions(self.root)
        self.repack({f"media/brightmaps/{mask.name}": raw})
        verify_editions(self.root)
        image.save(mask, compress_level=9)
        self.assertNotEqual(raw, mask.read_bytes())
        with self.assertRaisesRegex(ValueError, "brightmaps"):
            verify_editions(self.root)
        mask.unlink()
        with self.assertRaisesRegex(ValueError, "brightmaps"):
            verify_editions(self.root)

    def test_rejects_nested_sidecars_and_invalid_job_counts(self):
        with self.assertRaisesRegex(ValueError, "positive"):
            verify_editions(self.root, jobs=0)
        folder = edition_root(self.root, "faithful") / "brightmaps/orphan"
        folder.mkdir(parents=True)
        (folder / self.source.name).write_bytes(self.source.read_bytes())
        with self.assertRaisesRegex(ValueError, "orphan"):
            verify_editions(self.root)
