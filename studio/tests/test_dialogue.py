"""Private dialogue builds using a synthetic aliased message bank."""

import io
import json
import os
import shutil
import struct
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path

from ..project import dialogue as d

TOOL = d.paths.MODS_DIR / "build/tools/bof3"
CLI = shutil.which(os.getenv("BOF3_TOOL") or (TOOL if TOOL.is_file() else "bof3"))


class Dialogue(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.tree = self.root / "source"
        for folder in ("LOGO", "BIN/WORLD00"):
            (self.tree / folder).mkdir(parents=True)
        for file in ("SLUS_004.22", "SYSTEM.CNF", "BIN/untouched"):
            (self.tree / file).write_bytes(b"fixture")
        self.output = self.root / "private"
        self.text = "{BOX:06}A{NEWLINE}B{BOXEND:20}"
        self.doc = {
            "messages": [{"text": self.text, "slots": [0, 1]}],
            "slots": [0, 0, None],
        }
        self.patch = {"area": 2, "slot": 0, "text": self.text}

    def test_web_index_never_overwrites_or_partially_installs(self):
        target = self.root / "index.json"
        script = target.with_suffix(".js")
        script.write_text("untouched")
        with self.assertRaises(FileExistsError):
            d.publish_index({}, target, True)
        self.assertFalse(target.exists())
        self.assertEqual(script.read_text(), "untouched")
        script.unlink()
        d.publish_index({"version": 1, "banks": []}, target, True)
        self.assertEqual(
            script.read_text(),
            "window.dialogueData=" + target.read_text().strip() + ";\n",
        )
        self.assertEqual(target.stat().st_mode & 0o777, 0o600)

    def test_project_contract(self):
        self.assertEqual(
            d.changes({"version": 1, "changes": [self.patch]}), {2: {0: self.text}}
        )
        for edits in (
            [],
            [self.patch] * 2,
            [None],
            [dict(self.patch, slot=-1)],
            [dict(self.patch, area=True)],
            [dict(self.patch, filename="outside")],
        ):
            with self.subTest(edits=edits), self.assertRaises(ValueError):
                d.changes({"version": 1, "changes": edits})
        for v in (False, True, 1.0, 2):
            with self.assertRaises(ValueError):
                d.changes({"version": v, "changes": [self.patch]})

    def test_alias_and_control_guards(self):
        for slot in (1, 2, 99):
            with self.assertRaisesRegex(ValueError, "alias"):
                d.revise(self.doc, {slot: self.text})
        for text in (
            self.text + "Z",
            self.text.replace("06", "07"),
            self.text.replace("A", "{LINK:00}"),
            self.text.replace("{NEWLINE}", "\n"),
            self.text.replace("A", "@"),
            "{BOX:06}{NEWLINE}{BOXEND:20}",
        ):
            with self.subTest(text=text), self.assertRaises(ValueError):
                d.revise(self.doc, {0: text})
        result = d.revise(self.doc, {0: self.text.replace("A", "Test，test：1!")})
        self.assertEqual(result, [{"slot": 0, "slots": [0, 1]}])
        self.assertEqual(self.doc["slots"], [0, 0, None])

    def test_unknown_or_unterminated_rows_are_read_only(self):
        for text in ("{RAW:aa}A{END}", "{END}", "X{PAGE}", "X{BOX:06}"):
            self.assertFalse(d.editable(text))
        self.assertEqual(d.capacity(2049), 4096)
        self.assertEqual(d.capacity(40960), 40960)

    def test_independent_copy_ignores_drafts_and_rejects_links(self):
        (self.tree / "edits").mkdir()
        d.copy_disc(self.tree, self.output)
        self.assertFalse((self.output / "edits").exists())
        self.assertFalse(
            (self.tree / "BIN/untouched").samefile(self.output / "BIN/untouched")
        )
        (self.tree / "BIN/link").symlink_to(self.root)
        with self.assertRaisesRegex(ValueError, "Linked"):
            d.copy_disc(self.tree, self.root / "blocked")

    @unittest.skipUnless(CLI, "Requires the local bof3 assets CLI")
    def test_real_cli_roundtrip_and_growth(self):
        source = self.tree / "BIN/WORLD00/AREA002.EMI"
        prepared = self.root / "work/t2-prepared/messages/world00_area002.json"
        prepared.parent.mkdir(parents=True)
        raw = self.root / "raw.bin"
        payload = struct.pack("<3H", 6, 6, 8) + b"A\x00"
        raw.write_bytes(payload)
        header = struct.pack(
            "<II8sII4sH", 1, 1, b"MATH_TBL", 8, 0x80010000, payload[:4], 0
        )
        source.write_bytes(header.ljust(2048, b".") + payload.ljust(2048, b"_"))
        original = source.read_bytes()
        d.command(CLI, "assets", "export", "message", raw, "-o", prepared)
        index = self.root / "index.json"
        flags = ["--tree", str(self.tree), "--tool", CLI]
        d.main(["index", str(self.root), str(index), *flags])
        entry = d.read(index)["banks"][0]
        for _ in range(2):
            d.main(["refresh", str(self.root), *flags])
            self.assertEqual(d.read(self.root / "dialogue/index.json"), d.read(index))
            from ..project.indexes import published

            self.assertEqual(
                json.loads(published(self.root / "dialogue")), d.read(index)
            )
            self.assertFalse((self.root / "dialogue" / "index.js").exists())
        self.assertEqual(entry["messages"][0]["slots"], [0, 1])
        self.assertEqual(entry["limit"], 2048)
        edits = self.root / "changes.json"
        d.write(edits, {"version": 1, "changes": [dict(self.patch, text="Demo{END}")]})
        d.main(["build", str(self.root), str(edits), str(self.output), *flags])
        with redirect_stdout(io.StringIO()) as summary:
            d.main(["check", str(self.root), str(edits), *flags])
        self.assertEqual(
            json.loads(summary.getvalue()), d.read(self.output / "studio-dialogue.json")
        )
        target = self.output / "BIN/WORLD00/AREA002.EMI"
        self.assertEqual(
            target.read_bytes()[2048:2059], struct.pack("<3H", 6, 6, 11) + b"Demo\x00"
        )
        self.assertEqual(source.read_bytes(), original)
        metadata = (self.output / "studio-dialogue.json").read_text()
        self.assertNotIn(str(self.root), metadata)
        self.assertNotIn("Demo", metadata)
        with self.assertRaisesRegex(ValueError, "limit"):
            d.build(
                self.root,
                self.tree,
                CLI,
                self.root,
                {
                    "version": 1,
                    "changes": [dict(self.patch, text="Z" * 2048 + "{END}")],
                },
            )
