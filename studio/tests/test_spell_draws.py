"""BMAGIC page ownership, deduplication and optional Enhanced replay proof."""

import json
import os
import struct
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace

import numpy as np

from faithful import collect
from studio.rendering import spell_draws as draws
from studio.rendering.spells import Entry


def capture(folder, raw, *, page=832, clut=506 * 64):
    value = 14695981039346656037
    for byte in raw:
        value = ((value ^ byte) * 1099511628211) & 0xFFFFFFFFFFFFFFFF
    key = f"2x1-{value:016x}"
    meta = {
        "id": key,
        "width": 2,
        "height": 1,
        "page_x": page,
        "page_y": 256,
        "bpp": 0,
        "clut": clut,
    }
    (folder / (key + ".json")).write_text(json.dumps(meta))
    (folder / (key + ".bin")).write_bytes(raw)
    return meta


class SpellDrawTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.slots = [
            Entry(0, 3, 0x1A080200, bytes([0x21]) + bytes(4095)),
            Entry(1, 0, 0x80036C00, struct.pack("<HHH", 0, 31, 0x83E0) + bytes(506)),
        ]
        # Battle code flips the palette STP flags. RGB stays red then green.
        self.raw = bytes.fromhex("ff0000ff 00ff0000")

    def test_exact_sector_palette_and_runtime_stp(self):
        meta = capture(self.root, self.raw)
        capture(self.root, bytes.fromhex("ff000000 ff000000"))
        matches = list(draws.matches(self.slots, self.root))
        self.assertEqual(
            matches,
            [(meta, self.raw, {"exampleUV": [0, 0], "slots": [0], "paletteSlot": 1})],
        )
        capture(self.root, self.raw, clut=482 * 64)
        self.assertFalse(list(draws.matches(self.slots, self.root)))
        capture(self.root, self.raw, page=896)
        self.assertFalse(list(draws.matches(self.slots, self.root)))

    def test_eight_bit_overwrite_and_unowned_area(self):
        page = np.zeros((256, 128), dtype="<u2")
        page[0, 64] = 0x0201
        _, colors = draws.palette_page(page, self.slots, 1, 506 * 64)
        meta = {"width": 2, "height": 1, "page_x": 896, "bpp": 1}
        owner = np.zeros_like(page)
        self.assertIsNone(draws.locate(self.raw, meta, colors, owner))
        owner[0, 64] = 7
        self.assertEqual(
            draws.locate(self.raw, meta, colors, owner),
            {"exampleUV": [0, 0], "slots": [6]},
        )
        self.assertIsNone(draws.locate(bytes(8), meta, colors, owner))

    def test_invalid_key_and_existing_collision(self):
        meta = capture(self.root, self.raw)
        key = meta["id"]
        path = self.root / (key + ".bin")
        path.write_bytes(bytes.fromhex("ff000000 00ff00ff"))
        with self.assertRaisesRegex(ValueError, "Capture mismatch"):
            list(draws.matches(self.slots, self.root))
        results = [({"id": 93, "draws": {key: {}}}, {key: (meta, self.raw)})]
        with self.assertRaisesRegex(ValueError, "Inconsistent original"):
            draws.publish(
                self.root / "out", results, {key: {"source_sha256": "different"}}, {}
            )

    def test_shared_source_has_one_file_and_both_replays(self):
        meta = capture(self.root, self.raw)
        key = meta["id"]
        out = self.root / "out"
        results = [
            ({"id": i, "draws": {key: {}}}, {key: (meta, self.raw)}) for i in [3, 4]
        ]
        counts = draws.publish(out, results, {}, {})
        self.assertEqual(counts, {"total": 1, "matched": 2, "new": 1, "replayed": 2})
        item = draws.read(out / "index.json")["draws"][key]
        self.assertEqual(item["casts"], [3, 4])
        self.assertEqual(item["stpPixels"], 1)
        group, path = collect([("spells", out / "spells")])[key]
        self.assertEqual((group, path.read_bytes()), ("spells", self.raw))

    def test_reuse_keeps_updated_aliases_but_checks_source(self):
        archive = self.root / "work/t1-extracted/disc/fixture.EMI"
        archive.parent.mkdir(parents=True)
        archive.write_bytes(b"fixture")
        row = {
            "id": 93,
            "archive": "fixture.EMI",
            "loaded": 7233,
            "tick": 7426,
            "selection": 103,
            "ids": [93],
        }
        previous = {
            **row,
            "ids": [93, 195],
            "archiveSha256": draws.digest(archive),
            "draws": {},
        }
        cached, _ = draws.reuse(self.root, self.root, previous, row)
        self.assertEqual(cached["ids"], [93])
        archive.write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "Changed cast fixture"):
            draws.reuse(self.root, self.root, previous, row)

    def test_next_load_excluded_even_at_window_boundary(self):
        row = {"id": 93, "loaded": 7233, "tick": 7426}
        end = draws.last_frame(row, [])
        events = [
            {"image": "emi/bmagic/magic093/03", "vblank": 7233},
            {"image": "emi/bmagic/magic120/03", "vblank": end},
        ]
        self.assertEqual(draws.last_frame(row, events), end - 1)

    @unittest.skipUnless(
        os.getenv("SPELL_BINARY") and os.getenv("BOF3_DISC"),
        "requires Enhanced, USA disc, extracted Studio root and casts evidence",
    )
    def test_inferno_real_render_inputs(self):
        validation = Path(os.getenv("SPELL_VALIDATION", "build/validation")).resolve()
        row = next(
            r
            for r in draws.read(validation / "casts/index.json")["casts"]
            if r["id"] == 93
        )
        args = SimpleNamespace(
            binary=Path(os.environ["SPELL_BINARY"]).resolve(),
            disc=Path(os.environ["BOF3_DISC"]).resolve(),
            root=draws.paths.studio_root(),
            output=self.root / "out",
            validation=validation,
            work=validation / "casts/evidence",
        )
        proof, images = draws.capture(args, row)
        self.assertEqual(proof["status"], "matched")
        self.assertIn("130x192-55d8abc747d883f6", images)
        self.assertTrue(
            all(
                m["page_x"] == 832 and m["clut"] == 506 * 64 for m, _ in images.values()
            )
        )


class PublicDrawTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.source = self.root / "source"
        self.source.mkdir()
        self.small = "2x1-0123456789abcdef"
        self.large = "4x4-1234567890abcdef"
        self.other = "3x2-234567890abcdef0"
        self.keys = [self.small, self.large, self.other]
        self.owners = {
            key: {
                "id": key,
                "pack": "faithful-spells-01",
                "source_sha256": key,
                "width": int(key[0]),
                "height": int(key[2]),
            }
            for key in self.keys
        }
        self.index = {
            "version": 1,
            "inputs": {"private.cue": "hash"},
            "draws": {
                key: {"sha256": key, "stpPixels": 2, "casts": [93]} for key in self.keys
            },
            "casts": [
                {
                    "id": 93,
                    "status": "matched",
                    "proof": "private",
                    "draws": {
                        key: {
                            "slots": [4],
                            "paletteSlot": 5,
                            "exampleUV": [8, 7],
                            "clut": 506 * 64 + int(key == self.other),
                            "page_x": 832,
                            "page_y": 256,
                            "bpp": 0,
                        }
                        for key in self.keys
                    },
                },
                {"id": 94, "status": "no-upload", "draws": {}},
            ],
        }
        (self.source / "index.json").write_text(json.dumps(self.index))
        (self.root / "originals").mkdir()
        (self.root / "originals/textures.json").write_text(
            json.dumps(list(self.owners.values()))
        )

    def test_explicit_public_fields_and_bank_sort(self):
        result = draws.public_draws(self.index, self.owners)
        self.assertNotIn("private", json.dumps(result))
        self.assertEqual(result["editions"], [])
        self.assertEqual(result["casts"]["94"], {"status": "no-upload", "banks": []})
        first, second = result["casts"]["93"]["banks"]
        self.assertEqual(first["clut"], [0, 506])
        self.assertEqual(second["clut"], [16, 506])
        self.assertEqual([r["key"] for r in first["draws"]], [self.large, self.small])
        self.assertEqual(
            second["draws"][0],
            {
                "key": self.other,
                "pack": "faithful-spells-01",
                "width": 3,
                "height": 2,
                "uv": [8, 7],
                "stp": 2,
            },
        )

    def test_reject_bad_owner_or_placement(self):
        for field, value in (
            ("source_sha256", "other"),
            ("width", 5),
            ("pack", "faithful-x/../../../file"),
        ):
            altered = {
                **self.owners,
                self.large: {**self.owners[self.large], field: value},
            }
            with self.assertRaises(ValueError):
                draws.public_draws(self.index, altered)
        self.index["casts"][0]["draws"][self.large]["exampleUV"] = ["private", 0]
        with self.assertRaises(ValueError):
            draws.public_draws(self.index, self.owners)

    def test_install_idempotent_and_private_copy(self):
        for _ in range(2):
            self.assertEqual(
                draws.install(self.root, self.source),
                {"replayed": 2, "matched": 1, "total": 3},
            )
        self.assertEqual(
            (self.root / "work/spell-draws/index.json").read_bytes(),
            (self.source / "index.json").read_bytes(),
        )
        payload = (self.root / "spells/draws.json").read_bytes().strip()
        self.assertFalse((self.root / "spells/draws.js").exists())
        self.assertEqual(
            payload, json.dumps(json.loads(payload), separators=(",", ":")).encode()
        )
        self.assertNotIn(b'"inputs"', payload)

    def test_refresh_only_the_input_stamp_of_an_identical_replay(self):
        draws.install(self.root, self.source)
        evidence = self.root / "work/spell-draws/index.json"
        public = self.root / "spells/draws.json"
        before = public.read_bytes()
        first = evidence.read_bytes()
        self.index["inputs"] = {"engine": "new"}
        incoming = self.source / "index.json"
        incoming.write_text(json.dumps(self.index))
        draws.install(self.root, self.source)
        self.assertEqual(public.read_bytes(), before)
        self.assertNotEqual(first, evidence.read_bytes())
        updated = evidence.read_bytes()
        self.index["casts"][0]["proof"] = "different"
        incoming.write_text(json.dumps(self.index))
        with self.assertRaises(FileExistsError):
            draws.install(self.root, self.source)
        self.assertEqual(evidence.read_bytes(), updated)

    def test_only_installed_edition_labels_are_exposed(self):
        catalog = self.root / "editions/revamp/packs/catalog.json"
        catalog.parent.mkdir(parents=True)
        catalog.write_text("{}")
        draws.install(self.root, self.source)
        result = draws.read(self.root / "spells/draws.json")
        self.assertEqual(result["editions"], [{"id": "revamp", "label": "Revamp"}])

    def test_retired_script_does_not_conflict_or_get_overwritten(self):
        script = self.root / "spells/draws.js"
        script.parent.mkdir()
        script.write_text("custom")
        draws.install(self.root, self.source)
        self.assertEqual(script.read_text(), "custom")
        self.assertTrue((self.root / "spells/draws.json").is_file())

    def test_conflict_checked_before_any_writes(self):
        occupied = self.root / "spells/draws.json"
        occupied.parent.mkdir()
        occupied.write_text("custom")
        with self.assertRaises(FileExistsError):
            draws.install(self.root, self.source)
        self.assertEqual(occupied.read_text(), "custom")
        self.assertFalse((self.root / "work").exists())
