"""Frame-level tests with tiny native sprites, no model downloads or GPU."""

import errno
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from PIL import Image

from ..actors import sprite_aliases, sprites
from ..frames import frame_image


class Renderer:
    def __init__(self):
        self.seen = []

    def render(self, images, group):
        if group != "sprites" or any(i.mode != "RGB" for i in images.values()):
            raise AssertionError("Expected RGB sprites")
        self.seen.extend(images)
        return {k: i.resize((4 * i.width, 4 * i.height)) for k, i in images.items()}


class Sprites(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        prepared = self.root / "work/t2-prepared"
        prepared.mkdir(parents=True)
        self.tile = Image.new("RGBA", (5, 1), (255, 0, 255, 0))
        self.tile.putpixel((0, 0), (0, 0, 0, 255))
        self.tile.putpixel((4, 0), (0, 190, 20, 128))
        sheets = []
        sources = []
        for i in range(2):
            name = f"actor-s{i}"
            folder = self.root / "frames" / name
            folder.mkdir(parents=True)
            native = prepared / name
            native.mkdir()
            image = Image.new("RGBA", (8, 4))
            image.paste(self.tile, (i, 1))
            image.save(native / "0000.png")
            frame_image(self.tile).save(folder / "0000.png")
            record = {"file": "0000.png", "offset": [i * 4, 4], "size": [32, 16]}
            doc = {"frames": [record, record], "scale": 4, "id": name}
            (folder / "frames.json").write_text(json.dumps(doc))
            sheets.append({"id": name, "folder": name, "unique": 1})
            sources.append({"id": name, "frames_dir": str(native)})
        (prepared / "prepared.json").write_text(json.dumps({"sprites": sources}))
        (self.root / "frames/index.json").write_text(json.dumps(sheets))
        self.crops = sprites.collect(self.root)
        self.model = Renderer()

    def render(self, edition="revamp"):
        return sprites.render(self.root, self.crops, edition, lambda _: self.model)

    def test_parallel_collection_preserves_sheet_order_and_coverage(self):
        parallel = sprites.collect(self.root, 2)
        self.assertEqual(list(self.crops), list(parallel))
        self.assertEqual(
            sprites.manifest_for("revamp", parallel),
            sprites.manifest_for("revamp", self.crops),
        )
        for key in parallel:
            self.assertEqual(
                parallel[key].source.tobytes(), self.crops[key].source.tobytes()
            )

    def test_verify_every_preview_revision_and_source_coverage(self):
        from ..verify import verify_sprite_editions

        out = self.render()
        verify_sprite_editions(self.root, pixels=True)
        with self.assertRaisesRegex(
            ValueError, "missing or unexpected sprite editions"
        ):
            verify_sprite_editions(self.root, complete=True)
        with (
            patch.dict(sprites.EDITION_INFO["revamp"], revision=99),
            self.assertRaisesRegex(ValueError, "stale revamp"),
        ):
            verify_sprite_editions(self.root)
        Image.new("RGBA", (20, 4), "blue").save(next(out.glob("*/*.png")))
        with self.assertRaisesRegex(ValueError, "coverage"):
            verify_sprite_editions(self.root, pixels=True)

    def test_padding_preserves_disconnected_black_and_translucent_islands(self):
        (crop,) = self.crops.values()
        self.assertEqual(len(crop.paths), 2)
        self.assertEqual(crop.rgb.getpixel((1, 0)), (0, 0, 0))
        self.assertEqual(crop.rgb.getpixel((3, 0)), (0, 190, 20))
        self.assertEqual(crop.rgb.getpixel((4, 0)), (0, 190, 20))

    def test_duplicate_previews_share_only_within_edition_and_keep_alpha(self):
        self.assertEqual(self.render("bicubic"), self.root / "frames")
        self.assertFalse(self.model.seen)
        smooth = frame_image(self.tile).getchannel("A")
        crisp = self.tile.getchannel("A").resize(smooth.size, Image.Resampling.NEAREST)
        for edition, alpha in (("revamp", smooth), ("remaster", crisp)):
            out = self.render(edition)
            files = list(out.glob("*/*.png"))
            self.assertEqual(len(files), 2)
            self.assertTrue(files[0].samefile(files[1]))
            self.assertFalse(
                files[0].samefile(self.root / "frames" / files[0].relative_to(out))
            )
            if edition == "remaster":
                self.assertFalse(
                    files[0].samefile(out.parent / "revamp" / files[0].relative_to(out))
                )
            for path in files:
                with Image.open(path) as image:
                    self.assertEqual(image.getchannel("A").tobytes(), alpha.tobytes())
                    self.assertEqual(image.getpixel((10, 2)), (0, 0, 0, 0))
        self.assertEqual(len(self.model.seen), 2)

    def test_resume_reuses_only_verified_complete_files(self):
        with (
            patch.object(Path, "rename", side_effect=InterruptedError),
            self.assertRaises(InterruptedError),
        ):
            self.render()
        stage = self.root / "sprite-editions/.revamp.partial"
        self.assertFalse((stage.parent / "revamp").exists())
        with (
            patch.object(Path, "rename", side_effect=InterruptedError),
            self.assertRaises(InterruptedError),
        ):
            self.render()
        self.assertEqual(len(self.model.seen), 1)
        (stage / "actor-s0/0000.png").write_bytes(b"unfinished")
        self.render()
        self.assertFalse(stage.exists())
        self.render()
        self.assertEqual(len(self.model.seen), 2)

    def independent(self):
        with patch("os.link", side_effect=OSError(errno.EXDEV, "copies only")):
            out = self.render()
        a, b = sorted(out.glob("*/*.png"))
        self.assertFalse(a.samefile(b))
        self.assertEqual(a.read_bytes(), b.read_bytes())
        return out, a, b

    def audit(self, layer, apply=False):
        manifest = sprites.manifest_for("revamp", self.crops)
        return sprite_aliases.audit(layer, self.crops, manifest, apply=apply)

    def test_verify_then_link_and_repeat(self):
        out, a, b = self.independent()
        data = a.read_bytes()
        (out / "render.json").unlink()  # legacy complete edition
        report = self.audit(out)
        self.assertEqual((report.candidates, report.linked), (1, 0))
        self.assertGreater(report.reclaimable, 0)
        self.assertFalse(a.samefile(b))
        self.audit(out, True)
        self.assertTrue(a.samefile(b))
        self.assertEqual(a.read_bytes(), data)
        self.assertEqual(self.audit(out, True).linked, 1)
        self.assertEqual(self.audit(out).reclaimable, 0)
        sprite_aliases.publish(a, b"separate write")
        self.assertEqual(b.read_bytes(), data)

    def test_differing_render_is_retained_and_incomplete_rejected(self):
        out, a, b = self.independent()
        Image.new("RGBA", (20, 4), "blue").save(b)
        self.assertEqual(self.audit(out, True).variants, 1)
        self.assertFalse(a.samefile(b))
        b.write_bytes(b"unfinished")
        with self.assertRaises(OSError):
            self.audit(out, True)
        self.assertEqual(b.read_bytes(), b"unfinished")
        (out / "manifest.json").write_text("{}")
        with self.assertRaisesRegex(ValueError, "manifest"):
            self.audit(out, True)

    def test_cannot_reuse_external_inode_or_follow_link(self):
        out, a, b = self.independent()
        outside = self.root / "edit.png"
        outside.hardlink_to(a)
        with self.assertRaisesRegex(ValueError, "outside"):
            self.audit(out, True)
        self.assertFalse(b.samefile(outside))
        a.unlink()
        a.symlink_to(outside)
        with self.assertRaisesRegex(ValueError, "link"):
            self.audit(out, True)
        self.assertTrue(a.is_symlink())

    def test_changed_recipe_never_reuses_existing_layer(self):
        out = self.render()
        with (
            patch.dict(sprites.EDITION_INFO["revamp"], revision=99),
            self.assertRaisesRegex(ValueError, "Stale"),
        ):
            self.render()
        self.assertTrue(self.render().exists())
        self.assertEqual(len(self.model.seen), 1)
        (out / "render.json").unlink()
        with patch.dict(sprites.EDITION_INFO["revamp"], revision=1):
            self.assertEqual(self.render(), out)

    def test_bad_output_does_not_publish(self):
        with (
            patch.object(self.model, "render", return_value={}),
            self.assertRaisesRegex(ValueError, "Incomplete"),
        ):
            self.render()
        self.assertFalse((self.root / "sprite-editions/revamp").exists())
        self.assertTrue(self.render().exists())
