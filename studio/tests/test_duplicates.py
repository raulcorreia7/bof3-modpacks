"""Prove duplicate classes, palette maps, source validation and publication."""

import csv
import hashlib
import json
import tempfile
import unittest
import wave
from pathlib import Path

from PIL import Image

from ..inventory import FIELDS
from ..project import duplicates as dup


def write(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data))


def draw(root, index, pixels, rows, sources):
    key = f"{len(pixels)}x1-{index:016x}"
    data = b"".join(bytes(px) for px in pixels)
    source = f"work/render/00/{key}.bin"
    binary = root / source
    binary.parent.mkdir(parents=True, exist_ok=True)
    binary.write_bytes(data)
    sources[key] = source
    pack = "faithful-enemies-01"
    rows.append(
        {
            "id": key,
            "pack": pack,
            "width": len(pixels),
            "height": 1,
            "source_sha256": hashlib.sha256(data).hexdigest(),
        }
    )
    im = Image.new("RGBA", (len(pixels), 1))
    im.putdata([(*px[:3], 255 if any(px) else 0) for px in pixels])
    target = root / f"originals/{pack}/{key}.png"
    target.parent.mkdir(parents=True, exist_ok=True)
    im.save(target)
    return key


def captures(root):
    rows, sources = [], {}
    red, green, blue = (255, 0, 0, 0), (0, 255, 0, 0), (0, 0, 255, 0)
    zero = (0, 0, 0, 0)
    sequence = [red, green, red, zero]
    variants = [
        sequence,
        sequence,
        [(*red[:3], 255), green, red, zero],
        [blue, red, blue, zero],
        [red, red, green, zero],
    ]
    keys = [draw(root, i, pixels, rows, sources) for i, pixels in enumerate(variants)]
    write(root / "originals/textures.json", rows)
    write(root / "sources.json", sources)
    sets = [
        {"kind": "Character", "name": "Bat · #051", "keys": [0]},
        {"kind": "Character", "name": "/home/PRIVATE", "keys": [2]},
    ]
    write(root / "bindings/index.json", {"keys": keys, "sets": sets})
    return keys


def groups(doc):
    return {
        match["kind"]: [doc["items"][i]["id"] for i in match["members"]]
        for match in doc["groups"]
    }


class Duplicates(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.report = self.root / "duplicates"

    def test_exact_display_palette_shape_and_corresponding_swatches(self):
        a, copy, stp, swap, outline = captures(self.root)
        summary = dup.build(self.root)
        self.assertEqual(len(summary["sections"]), 1)
        row = summary["sections"][0]
        self.assertEqual(row["total"], 5)
        self.assertEqual(row["matched"], 5)
        self.assertTrue(all(row[k] == 1 for k in dup.KINDS))
        doc = json.loads((self.report / "textures.json").read_bytes())
        self.assertEqual(
            groups(doc),
            {
                "exact": [a, copy],
                "display": [a, stp],
                "palette": [a, swap],
                "shape": [a, outline],
            },
        )
        items = {item["id"]: item for item in doc["items"]}
        self.assertIn("Bat · #051", items[a]["label"])
        self.assertNotIn("PRIVATE", json.dumps(doc))
        self.assertEqual(items[a]["swatches"], ["FF0000", "00FF00"])
        self.assertEqual(items[swap]["swatches"], ["0000FF", "FF0000"])
        with (self.report / "textures.csv").open(newline="") as source:
            pairs = [
                r["corresponding_rgb"]
                for r in csv.DictReader(source)
                if r["kind"] == "palette"
            ]
        self.assertEqual(pairs, ["#FF0000 #00FF00", "#0000FF #FF0000"])
        self.assertEqual(summary, dup.build(self.root))

    def test_opaque_fills_and_no_repeated_colors_cannot_prove_a_swap(self):
        a, b, c = (bytes((x, 33, 44, 255)) for x in range(3))
        for pixels in (a + a + a, a + b + c, bytes(12)):
            proof = dup.signature((3, 1), pixels)
            self.assertFalse(proof.palette)
            self.assertFalse(proof.shape)
        self.assertNotEqual(
            dup.signature((3, 1), a + b + a).palette,
            dup.signature((3, 1), a + b + a[:3] + b"\x80").palette,
        )

    def test_wrong_coverage_and_changed_raw_draw_leave_report_untouched(self):
        key = captures(self.root)[0]
        dup.build(self.root)
        before = {p: p.read_bytes() for p in self.report.iterdir()}
        png = self.root / f"originals/faithful-enemies-01/{key}.png"
        Image.new("RGBA", (4, 1)).save(png)
        with self.assertRaisesRegex(ValueError, "PNG differs"):
            dup.build(self.root)
        (self.root / f"work/render/00/{key}.bin").write_bytes(bytes(16))
        with self.assertRaisesRegex(ValueError, "Render source changed"):
            dup.build(self.root)
        self.assertEqual(before, {p: p.read_bytes() for p in self.report.iterdir()})

    def test_unknown_output_and_source_aliases_fail_closed(self):
        key = captures(self.root)[0]
        with self.assertRaises(FileExistsError):
            dup.build(self.root, self.root / "originals")
        png = self.root / f"originals/faithful-enemies-01/{key}.png"
        saved = png.rename(self.root / "private.png")
        png.symlink_to(saved)
        with self.assertRaises(ValueError):
            dup.build(self.root)
        self.assertFalse((self.report / "index.json").exists())

    def test_cells_trim_padding_and_clips_preserve_offsets_timing_and_one_palette(self):
        prepared = self.root / "work/t2-prepared"
        red, blue, green = (bytes((x, 15, 20, 255)) for x in range(3))
        a, b = red + blue + red, green + red + green
        variants = [
            (a, a, 0, 55),
            (b, b, 0, 55),
            (a, b, 0, 55),
            (a, a, 1, 55),
            (a, a, 0, 80),
        ]
        sheets = []
        for i, (first, last, x, duration) in enumerate(variants):
            bank = f"sheet_{i}"
            sheets.append({"bank": bank, "section": 0})
            folder = prepared / "sprites" / bank
            (folder / "s0_frames").mkdir(parents=True)
            for n, pixels in enumerate((first, last)):
                image = Image.new("RGBA", (4, 1))
                image.paste(Image.frombytes("RGBA", (3, 1), pixels), (x, 0))
                image.save(folder / f"s0_frames/{n:04}.png")
            tags = [{"name": "Walk", "direction": "forward", "from": 0, "to": 1}]
            write(
                folder / "s0.json",
                {"frames": [{"duration": duration}] * 2, "meta": {"frameTags": tags}},
            )
        write(prepared / "prepared.json", {"sprites": sheets})
        dup.build(self.root)
        clips = json.loads((self.report / "animations.json").read_text())
        self.assertEqual(groups(clips), {"palette": ["sheet_0-s0#0", "sheet_1-s0#0"]})
        cells = json.loads((self.report / "cells.json").read_text())
        self.assertEqual(len([g for g in cells["groups"] if g["kind"] == "exact"]), 2)
        self.assertEqual(len(cells["items"]), 10)

    def test_audio_identity_includes_rate_and_loop_points(self):
        signatures = []
        for rate, loop in (
            (22050, None),
            (22050, None),
            (44100, None),
            (22050, (1, 4)),
        ):
            path = self.root / f"{len(signatures)}.wav"
            with wave.open(str(path), "wb") as clip:
                clip.setnchannels(1)
                clip.setsampwidth(2)
                clip.setframerate(rate)
                clip.writeframes(b"\x01\x02" * 4)
            signatures.append(dup.pcm(path, loop).exact)
        self.assertEqual(len(set(signatures)), 3)
        with self.assertRaisesRegex(ValueError, "Invalid sample loop"):
            dup.pcm(path, (2, 5))

    def test_audio_cues_keep_separate_ids_and_ignore_container_padding(self):
        prepared = self.root / "work/t2-prepared"
        tracks = []
        for cue in ("first", "second"):
            path = prepared / f"audio/movie/{cue}.wav"
            path.parent.mkdir(parents=True, exist_ok=True)
            with wave.open(str(path), "wb") as clip:
                clip.setparams((1, 2, 22050, 0, "NONE", "not compressed"))
                clip.writeframes(b"\x01\x02" * 4)
            tracks.append(
                {"id": f"audio:movie:{cue}", "path": str(path), "group": "movie"}
            )
        with path.open("ab") as stream:
            stream.write(b"container padding")
        write(prepared / "prepared.json", {"audio": tracks})
        dup.build(self.root)
        document = json.loads((self.report / "audio.json").read_bytes())
        self.assertEqual(groups(document), {"exact": [t["id"] for t in tracks]})
        self.assertNotIn(str(self.root), json.dumps(document))

    def test_missing_and_inconsistent_sources_fail_before_publication(self):
        with self.assertRaisesRegex(ValueError, "No source assets"):
            dup.build(self.root)
        prepared = self.root / "work/t2-prepared"
        sheet = {"bank": "actor", "section": 0, "frame_count": 1}
        write(prepared / "prepared.json", {"sprites": [sheet]})
        write(prepared / "sprites/actor/s0.json", {"frames": []})
        with self.assertRaisesRegex(ValueError, "Stale frame count"):
            dup.build(self.root)
        self.assertFalse((self.report / "index.json").exists())

    def test_only_public_prepared_inventory_enters_the_report(self):
        folder = self.root / "catalog"
        folder.mkdir()
        with (folder / "inventory.csv").open("w", newline="") as stream:
            writer = csv.writer(stream)
            writer.writerow(FIELDS)
            for stage, file in (
                ("Disc", "work/t1-extracted/disc/PRIVATE.EMI"),
                ("Prepared", "work/t2-prepared/private.dat"),
                ("Prepared", "work/t2-prepared/terrain/a.png"),
                ("Prepared", "work/t2-prepared/terrain/b.png"),
            ):
                path = self.root / file
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(b"abc")
                writer.writerow((stage, "", "", "", "PRIVATE", "", "", file, 3))
        out = self.root / "analysis"
        stats = dup.build(self.root, out)["sections"][0]
        self.assertEqual(stats["total"], 2)
        self.assertEqual(stats["exact"], 1)
        for p in out.iterdir():
            self.assertNotIn("private", p.read_text().lower())
            self.assertNotIn(str(self.root), p.read_text())
