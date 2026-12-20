import tempfile
import unittest
from io import BytesIO
from pathlib import Path

from PIL import Image

from pack_writer import write_pack

from ..import_image import import_image

KEY = "4x2-0123456789abcdef"


class ImageImportTests(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        self.edits = self.root / "edits"
        self.source = self.root / "source.png"
        base = BytesIO()
        Image.new("RGB", (16, 8), "blue").save(base, format="PNG")
        write_pack(
            self.root / "faithful-test.pk4",
            {f"media/render/{KEY}.png": base.getvalue()},
        )

    def test_formats(self):
        for fmt in ("WEBP", "JPEG", "TIFF", "PNG"):
            with self.subTest(fmt=fmt):
                Image.new("RGB", (8, 4), "red").save(self.source, format=fmt)
                path = import_image(self.root, KEY, self.source, self.edits / fmt)
                with Image.open(path) as output:
                    self.assertEqual(
                        (output.format, output.size, output.mode),
                        ("PNG", (16, 8), "RGB"),
                    )
                    self.assertGreater(output.getpixel((0, 0))[0], 245)

    def test_transparency_and_existing_output(self):
        Image.new("RGBA", (16, 8), (255, 0, 0, 0)).save(self.source)
        path = import_image(self.root, KEY, self.source, self.edits)
        with Image.open(path) as output:
            self.assertEqual(output.getpixel((0, 0)), (0, 0, 255))
        with self.assertRaises(FileExistsError):
            import_image(self.root, KEY, self.source, self.edits)

    def test_invalid_key_or_aspect(self):
        Image.new("RGB", (8, 8)).save(self.source)
        for key in (KEY, "../escape", "8x8-0123456789abcdef"):
            with self.assertRaises(ValueError):
                import_image(self.root, key, self.source, self.edits)
        self.assertFalse(self.edits.exists())
