import base64
import csv
import gzip
import json
import tempfile
import unittest
from pathlib import Path

from .. import previews


class PreviewTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        (self.root / "work").mkdir()
        (self.root / "catalog").mkdir()

    def test_lazy_blocks_are_bounded_and_do_not_execute_source_text(self):
        with (self.root / "catalog/inventory.csv").open("w", newline="") as stream:
            out = csv.writer(stream)
            out.writerow(["path"])
            out.writerow(["work/file.bin"])
            for _ in range(previews.BLOCK - 1):
                out.writerow(["work/file.png"])
            out.writerow(["work/file.h"])
        for name in ("file.bin", "file.h"):
            (self.root / "work" / name).write_bytes(b"</script>" * 1000)
        previews.build(self.root)
        for block, name, size in [(0, "file.bin", 256), (1, "file.h", 3072)]:
            file = self.root / f"catalog/local-previews/{block}.json"
            text = file.read_text()
            self.assertNotIn("</script>", text)
            obj = json.loads(text)
            self.assertEqual(list(obj), ["work/" + name])
            self.assertEqual(len(base64.b64decode(obj["work/" + name])), size)

    def test_mesh_sidecars_round_trip_with_bounded_inflation(self):
        root = self.root / "work/t2-prepared/meshes"
        root.mkdir(parents=True)
        for name in ("world00_area024.layout.json", "world00_area024.area.json"):
            file = root / name
            original = b'{"value":"' + b"x" * 300000 + b'"}'
            file.write_bytes(original)
            data = previews.header(self.root, str(file.relative_to(self.root)))
            self.assertTrue(data.startswith("gzip:"))
            self.assertEqual(
                gzip.decompress(base64.b64decode(data[5:])), original[:262144]
            )

    def test_banked_palette_keeps_all_words(self):
        file = self.root / "work/colors.clut"
        payload = bytes(range(256)) * 24
        file.write_bytes(payload)
        data = previews.header(self.root, "work/colors.clut")
        self.assertEqual(base64.b64decode(data), payload)

    def test_no_outside_headers(self):
        private = self.root / "save.bin"
        private.write_bytes(b"private")
        (self.root / "work/alias").symlink_to(private)
        for path in ["save.bin", "work/alias", "work/../save.bin"]:
            with self.assertRaises(ValueError):
                previews.local(self.root, path)
