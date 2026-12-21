"""Small synthetic assets exercise the study without a disc, GPU or model weights."""

import json
import tempfile
import unittest
from io import BytesIO
from pathlib import Path
from zipfile import ZipFile

from PIL import Image

from ..processing import benchmark as study


def png(image):
    file = BytesIO()
    image.save(file, format="PNG")
    return file.getvalue()


class MeasurementTests(unittest.TestCase):
    def setUp(self):
        self.source = Image.new("RGBA", (5, 5), "black")
        self.source.paste("white", (2, 0, 3, 5))
        self.output = self.source.resize((20, 20), Image.Resampling.NEAREST)

    def test_exact_native_cycle_and_grid_lock(self):
        row = study.measure(self.source, self.output)
        self.assertAlmostEqual(row["grid"], 1)
        for key in [
            "shape",
            "stroke",
            "excursion",
            "cycle",
            "chroma",
            "change",
            "halo_rate",
        ]:
            self.assertAlmostEqual(row[key], 0, places=4)
        with self.assertRaisesRegex(ValueError, "4×"):
            study.measure(self.source, self.source)

    def test_lost_stroke_and_signed_reversal(self):
        for color in ("black", "white"):
            blank = Image.new("RGBA", self.output.size, color)
            self.assertAlmostEqual(study.measure(self.source, blank)["stroke"], 1)
        reversed_edge = Image.new("RGBA", self.output.size, "white")
        reversed_edge.paste("black", (8, 0, 12, 20))
        self.assertAlmostEqual(study.measure(self.source, reversed_edge)["stroke"], 1)

    def test_unrelated_chroma_and_unsupported_detail(self):
        source = Image.new("RGBA", (4, 4), "grey")
        output = Image.new("RGBA", (16, 16), "red")
        self.assertGreater(study.measure(source, output)["chroma"], 80)
        # Native cell averages match exactly, while 4× false texture remains.
        output = Image.new("RGBA", (16, 16), "grey")
        for i in range(0, 16, 2):
            output.paste((96, 96, 96, 255), (i, 0, i + 1, 16))
            output.paste((160, 160, 160, 255), (i + 1, 0, i + 2, 16))
        row = study.measure(source, output)
        self.assertEqual(row["cycle"], 0)
        self.assertAlmostEqual(row["excursion"], 32, places=4)
        self.assertAlmostEqual(row["change"], 32, places=4)
        self.assertEqual(row["halo_rate"], 1)

    def test_change_inside_edge_range_does_not_count_as_halo(self):
        soft = self.source.resize(self.output.size, Image.Resampling.BILINEAR)
        row = study.measure(self.source, soft)
        self.assertGreater(row["change"], 0)
        self.assertEqual(row["halo_rate"], 0)
        original = {key: row[key] for key in study.BUDGET}
        self.assertEqual(study.score(row, "fields"), study.score(original, "fields"))

    def test_exact_eight_level_step_is_below_the_overshoot_cutoff(self):
        source = Image.new("RGBA", (4, 4), (109, 109, 109, 255))
        for delta, expected in ((8, 0), (9, 1)):
            color = (109 + delta,) * 3 + (255,)
            output = Image.new("RGBA", (16, 16), color)
            self.assertEqual(study.measure(source, output)["halo_rate"], expected)

    def test_alpha_and_hidden_rgb(self):
        self.source.paste((255, 0, 0, 0), (0, 0, 1, 1))
        self.output.paste((0, 255, 255, 0), (0, 0, 4, 4))
        row = study.measure(self.source, self.output)
        self.assertEqual(row["cycle"], 0)
        self.assertEqual(row["shape"], 0)
        self.output.putalpha(255)
        self.assertAlmostEqual(study.measure(self.source, self.output)["shape"], 1 / 25)

    def test_template_matches_count_ties(self):
        same = study.luma_pair(study.channels(self.source))
        other = study.luma_pair(
            study.channels(Image.new("RGBA", self.source.size, "white"))
        )
        self.assertEqual(
            study.nearest_glyph(self.output, {"I": same, "X": other}), ["I"]
        )
        self.assertEqual(
            study.nearest_glyph(self.output, {"l": same, "I": same}), ["I", "l"]
        )

    def test_reference_quartiles_are_paired(self):
        direct = study.measure(self.source, self.output)
        blurred = study.measure(self.source, self.source.resize(self.output.size))
        rows = study.ranking(
            {"bicubic": [direct, blurred], "trial": [blurred, direct]}, "fields"
        )
        ref = next(r for r in rows if r["edition"] == "bicubic")
        trial = next(r for r in rows if r["edition"] == "trial")
        self.assertEqual(ref["bicubic_delta_quartiles"], [0, 0, 0])
        lo, median, hi = trial["bicubic_delta_quartiles"]
        self.assertLess(lo, 0)
        self.assertEqual(median, 0)
        self.assertGreater(hi, 0)


class CatalogTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.packs = self.root / "editions/test/packs"
        self.packs.mkdir(parents=True)

    def test_actor_group_counts_aliases_once_and_checks_coverage(self):
        original = self.root / "originals/faithful-heroes-01"
        original.mkdir(parents=True)
        image = Image.new("RGBA", (4, 4), "black")
        image.putpixel((0, 0), (255, 0, 0, 255))
        archive = self.packs / "test-heroes-01.pk4"
        with ZipFile(archive, "w") as z:
            for name in ("native.png", "battle.png"):
                image.save(original / name)
                z.writestr("media/render/" + name, png(image.resize((16, 16))))
        job = (self.root, "heroes-01", [(0, ["native", "battle"])], ["test"])
        samples, result = study.actor_pack(job)
        self.assertEqual(len(samples), 1)
        self.assertEqual(len(result["test"][1]), 1)
        with ZipFile(archive, "a") as z:
            z.writestr("media/coverage/battle.png", png(Image.new("L", (16, 16))))
        with self.assertRaisesRegex(ValueError, "Different actor alias"):
            study.actor_pack(job)
        image.putpixel((0, 0), (255, 0, 0, 0))
        image.save(original / "battle.png")
        with self.assertRaisesRegex(ValueError, "Different native actor aliases"):
            study.actor_pack(job)

    def test_installed_coverage_exact_cutoff(self):
        sample = study.Sample(
            "icons-01/key.png", Image.new("RGBA", (1, 1), "white"), False
        )
        alpha = Image.new("L", (4, 4), 127)
        alpha.putpixel((0, 0), 128)
        with ZipFile(self.packs / "test-icons-01.pk4", "w") as z:
            z.writestr("media/render/key.png", png(Image.new("RGB", (4, 4), "red")))
            z.writestr("media/coverage/key.png", png(alpha))
        actual = sample.output(self.root, "test")
        self.assertEqual(actual.getpixel((0, 0)), (255, 0, 0, 255))
        self.assertEqual(actual.getpixel((1, 0)), (255, 0, 0, 0))

    def test_frame_index_ignores_uncooked_duplicates(self):
        folder = "enemy_001-s0"
        frames = self.root / "frames" / folder
        frames.mkdir(parents=True)
        (frames.parent / "index.json").write_text(json.dumps([{"folder": folder}]))
        (frames / "frames.json").write_text(
            json.dumps({"frames": [{"file": "0001.png"}] * 2})
        )
        files = self.root / "work/t2-prepared/sprites/enemy_001/s0_frames"
        files.mkdir(parents=True)
        source = Image.new("RGBA", (5, 5))
        source.paste("white", (1, 1, 3, 4))
        source.putpixel((1, 1), (255, 0, 0, 255))
        for name in ("0000.png", "0001.png"):
            source.save(files / name)
        (sample,) = study.candidates(self.root, "enemies")
        self.assertEqual(sample.name, "enemy_001-s0/0001.png")
        self.assertEqual(sample.source.size, (2, 3))

    def test_stable_cohort_and_reports(self):
        original = self.root / "originals/faithful-icons-01"
        original.mkdir(parents=True)
        with ZipFile(self.packs / "test-icons-01.pk4", "w") as z:
            for i in range(9):
                image = Image.new("RGBA", (4, 4), "black")
                image.putpixel((0, 0), (255, i % 8, 0, 255))
                image.save(original / f"{i}.png")
                z.writestr(f"media/render/{i}.png", png(image.resize((16, 16))))
        # Use the known edition label for the rendered contact sheet.
        (self.root / "editions/test").rename(self.root / "editions/ink")
        path = self.root / "editions/ink/packs/test-icons-01.pk4"
        path.rename(path.with_name("ink-icons-01.pk4"))
        info = study.audit(self.root, self.root, "icons", ["ink"], 16)
        self.assertEqual((info["count"], info["held_count"]), (8, 2))
        result = json.loads((self.root / "icons.json").read_text())
        self.assertEqual(result["held_indices"], [0, 4])
        self.assertNotIn(result["examples"]["stress"], result["held_indices"])
        self.assertEqual(
            result["samples"], [s.name for s in study.candidates(self.root, "icons")]
        )
        self.assertTrue((self.root / "icons-review.png").is_file())
