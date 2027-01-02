"""Exercise Enhanced command construction while staged archives are still available."""

import json
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from io import BytesIO, StringIO
from pathlib import Path
from unittest.mock import patch
from zipfile import ZipFile

from PIL import Image

from faithful import catalog
from pack_writer import write_pack

from .. import launch
from ..build import PROFILES, profile
from ..rendering.comparison import CONTROLS, settings
from ..styles import edition_root
from .test_game_data import fixture, herb, recipe


def png(color):
    data = BytesIO()
    Image.new("RGB", (4, 4), color).save(data, "PNG")
    return data.getvalue()


KEY = "1x1-0123456789abcdef"
RENDER = f"media/render/{KEY}.png"
OTHER = "media/render/1x1-fedcba9876543210.png"


class Launch(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.enterContext(patch.object(launch.paths, "MODS_DIR", self.root))
        addon = self.root / "packs/battle-chain"
        addon.mkdir(parents=True)
        (addon / "mod.toml").write_text('id = "battle-chain"\n')
        for edition, color in [("revamp", "blue"), ("hd", "red")]:
            folder = edition_root(self.root, edition) / "packs"
            folder.mkdir(parents=True)
            for name, quality in PROFILES.items():
                stem = f"{edition}-{name}"
                write_pack(
                    folder / f"{stem}.pk4",
                    {
                        "mod.toml": f'api_version=1\nid="{stem}"\nprofile="profile.toml"'.encode(),
                        "profile.toml": profile(quality),
                    },
                )
            stem = f"{edition}-title-01"
            write_pack(
                folder / f"{stem}.pk4",
                {
                    "mod.toml": f'api_version=1\nid="{stem}"\ntextures=true'.encode(),
                    RENDER: png(color),
                    OTHER: png(color),
                },
            )
            catalog(folder, edition)
        self.packs = edition_root(self.root, "revamp") / "packs"
        self.base = ["--edition", "revamp", "--packs", str(self.packs)]

    def invoke(self, *args, inspect=None):
        with (
            patch.object(launch.subprocess, "run", side_effect=inspect) as process,
            redirect_stdout(StringIO()),
        ):
            launch.main(["--disc", "game.cue", *args])
        process.assert_called_once()
        self.assertTrue(process.call_args.kwargs["check"])
        return process.call_args.args[0]

    def test_control_without_archives(self):
        for mode in CONTROLS:
            with self.subTest(mode=mode):
                cmd = self.invoke(
                    "--control",
                    mode,
                    "--filter",
                    "bilinear",
                    "--output-filter",
                    "cas",
                    "--",
                    "--headless",
                )
                display = settings(mode, present=False)
                self.assertEqual(cmd[1 : 1 + len(display)], display)
                self.assertNotIn("--mod", cmd)
                self.assertNotIn("--mods-dir", cmd)
                self.assertIn("video.tex_3d_filter=bilinear", cmd)
                self.assertIn("video.present_shader=cas", cmd)
                self.assertEqual(cmd[-2:], ["--headless", Path("game.cue")])
                self.assertIn(
                    "video.radiance_cascades=" + ("high" if mode == "lit" else "off"),
                    cmd,
                )

    def test_profile_only_once(self):
        for name, quality in PROFILES.items():
            cmd = self.invoke(
                *self.base, "--profile", name, "--wide", "21_9", "--motion", "smooth"
            )
            self.assertEqual(cmd.count("--mod"), 2)
            self.assertIn(f"revamp-{name}", cmd)
            for value in (
                "texture_policy=all",
                "texture_scale=4x",
                f"radiance_cascades={quality}",
                "motion_interpolation=smooth",
                "widescreen=21_9",
                "precise_geometry=true",
            ):
                self.assertIn("video." + value, cmd)

    def test_mixed_archive_texture_and_script(self):
        addons = self.root / "addons"
        addons.mkdir()
        (addons / "battle-chain.pk4").write_bytes(b"script")

        def inspect(cmd, check):
            folder = cmd[cmd.index("--mods-dir") + 1]
            with ZipFile(folder / "hd-title-01.pk4") as combined:
                self.assertEqual(combined.read(RENDER), png("blue"))
                self.assertEqual(combined.read(OTHER), png("red"))
            self.assertEqual((folder / "battle-chain.pk4").read_bytes(), b"script")

        cmd = self.invoke(
            *self.base,
            "--mix",
            "title=revamp",
            "--mix",
            "title-01=hd",
            "--texture",
            f"{KEY}=revamp",
            "--addon",
            "battle-chain",
            inspect=inspect,
        )
        self.assertFalse(cmd[cmd.index("--mods-dir") + 1].exists())
        self.assertIn("revamp-balanced", cmd)
        self.assertIn("hd-title-01", cmd)
        self.assertEqual(cmd.count("--mod"), 3)

    def test_texture_map_combines_with_mix_without_passing_filename(self):
        path = self.root / "private choices"
        path.write_text(json.dumps({KEY: "revamp"}))

        def inspect(cmd, check):
            self.assertNotIn(str(path), [str(arg) for arg in cmd])
            directory = cmd[cmd.index("--mods-dir") + 1]
            with ZipFile(directory / "hd-title-01.pk4") as combined:
                self.assertEqual(combined.read(RENDER), png("blue"))
                self.assertEqual(combined.read(OTHER), png("red"))

        self.invoke(
            *self.base,
            "--mix",
            "title=hd",
            "--textures-json",
            str(path),
            inspect=inspect,
        )

    def test_large_texture_map_and_limit(self):
        path = self.root / "textures.json"
        entries = {f"16x16-{n:016x}": "hd" for n in range(135461)}
        path.write_text(json.dumps(entries))
        self.assertEqual(launch.texture_map(path), entries)
        with path.open("ab") as stream:
            stream.truncate(launch.TEXTURE_MAP_LIMIT + 1)
        with self.assertRaisesRegex(ValueError, "12 MiB"):
            launch.texture_map(path)

    def test_invalid_texture_map_never_reaches_engine(self):
        path = self.root / "private-map"
        valid = json.dumps({KEY: "hd"}).encode()
        duplicate = f'{{"{KEY}":"hd","{KEY}":"revamp"}}'.encode()
        for data, flags in [
            (duplicate, self.base),
            (b"[]", self.base),
            (b'{"bad":1}', self.base),
            (b"null", self.base),
            (b"{", self.base),
            (b"\xff", self.base),
            (b"[" * 2000, self.base),
            (b'{"unknown":"hd"}', self.base),
            (json.dumps({KEY: "absent"}).encode(), self.base),
            (json.dumps({KEY: None}).encode(), self.base),
            (valid, [*self.base, "--texture", f"{KEY}=revamp"]),
            (valid, ["--control", "original"]),
            (valid, ["--media-only"]),
        ]:
            path.write_bytes(data)
            with (
                self.subTest(data=data, flags=flags),
                patch.object(launch.subprocess, "run") as process,
                redirect_stderr(StringIO()) as stderr,
            ):
                with self.assertRaises(SystemExit) as caught:
                    launch.main(
                        ["--disc", "game.cue", *flags, "--textures-json", str(path)]
                    )
                self.assertEqual(caught.exception.code, 2)
                self.assertNotIn(str(path), stderr.getvalue())
                process.assert_not_called()

    def test_local_edit_replaces_mixed_archive(self):
        cmd = self.invoke(
            *self.base,
            "--mix",
            "title=hd",
            "--override",
            str(self.packs / "revamp-title-01.pk4"),
        )
        self.assertIn("revamp-title-01", cmd)
        self.assertNotIn("hd-title-01", cmd)

    def test_item_edits_pack_once(self):
        def build(folder, *, edits):
            self.assertEqual(edits, self.root)
            folder.mkdir()
            path = folder / "illustrated-items.pk4"
            path.write_bytes(b"edited")
            return path

        def inspect(cmd, check):
            folder = cmd[cmd.index("--mods-dir") + 1]
            self.assertEqual((folder / "illustrated-items.pk4").read_bytes(), b"edited")

        with patch("studio.artwork.items.build", side_effect=build):
            cmd = self.invoke(
                *self.base,
                "--addon",
                "illustrated-items",
                "--item-edits",
                str(self.root),
                inspect=inspect,
            )
        self.assertEqual(cmd.count("illustrated-items"), 1)

    def test_game_data_uses_temporary_pack_with_extracted_disc(self):
        fixture(self.root)
        edits = self.root / "item edits.json"
        edits.write_text(json.dumps(recipe(herb())))
        disc = self.root / "disc copy"
        disc.mkdir()

        def inspect(cmd, check):
            self.assertEqual(cmd[-1], disc)
            self.assertEqual(cmd.count("my-mod"), 1)
            self.assertNotIn(edits, cmd)
            with ZipFile(cmd[cmd.index("--mods-dir") + 1] / "my-mod.zip") as pack:
                self.assertEqual(
                    set(pack.namelist()), {"scripts/data.luau", "mod.toml"}
                )
                self.assertEqual(
                    pack.read("scripts/data.luau"),
                    b'data.patch("items",3,{price=50})\n',
                )

        for mix in [[], ["--mix", "title=hd"]]:
            cmd = self.invoke(
                *self.base,
                *mix,
                "--disc",
                str(disc),
                "--game-data",
                str(edits),
                inspect=inspect,
            )
            self.assertFalse(cmd[cmd.index("--mods-dir") + 1].exists())
            self.assertFalse((self.packs / "my-mod.zip").exists())
            self.assertFalse(any(disc.iterdir()))

    def test_game_data_rejects_scripts_duplicates_and_collisions(self):
        fixture(self.root)
        edits = self.root / "edits.json"
        doc = recipe(herb())
        (self.root / "addons").mkdir()
        (self.root / "addons/battle-chain.pk4").touch()
        for data, flags, error in [
            (json.dumps(doc | {"script": "unsafe"}), [], "requires exactly"),
            (json.dumps(doc | {"id": "../unsafe"}), [], "pack ID"),
            (json.dumps(recipe(herb("script()"))), [], "price"),
            ('{"id":"a","id":"b"}', [], "Duplicate JSON"),
            (json.dumps(doc | {"id": "revamp-balanced"}), [], "Duplicate selected mod"),
            (
                json.dumps(doc | {"id": "hd-title-01"}),
                ["--mix", "title=hd"],
                "Duplicate selected mod",
            ),
            (
                json.dumps(doc | {"id": "battle-chain"}),
                ["--addon", "battle-chain"],
                "Duplicate selected mod",
            ),
        ]:
            edits.write_text(data)
            with (
                self.subTest(data=data),
                patch.object(launch.subprocess, "run") as process,
                redirect_stderr(StringIO()) as stderr,
            ):
                with self.assertRaises(SystemExit):
                    launch.main(
                        [
                            "--disc",
                            "game.cue",
                            *self.base,
                            *flags,
                            "--game-data",
                            str(edits),
                        ]
                    )
                process.assert_not_called()
                self.assertIn(error, stderr.getvalue())

    def test_mod_catalog_limit(self):
        with self.assertRaisesRegex(ValueError, "256"):
            launch.stage_addons(self.root, list(range(256)), [Path("extra.pk4")])

    def test_bad_arguments_skip_launch(self):
        for args in [
            ["--control", "original", "--game-data", "absent.json"],
            ["--media-only", "--game-data", "absent.json"],
            [*self.base, "--control", "plain"],
            [*self.base, "--mix", "title=hd", "--mix", "title=revamp"],
            [*self.base, "--texture", "bogus=hd"],
            [*self.base, "--item-edits", str(self.root)],
        ]:
            with (
                self.subTest(args=args),
                redirect_stderr(StringIO()),
                self.assertRaises(SystemExit) as caught,
            ):
                self.invoke(*args)
            self.assertEqual(caught.exception.code, 2)

    def test_isolated_control_and_media_only(self):
        def inspect(cmd, check):
            folder = cmd[cmd.index("--mods-dir") + 1]
            self.assertTrue(folder.is_dir())
            self.assertFalse(any(folder.iterdir()))

        for args in [("--control", "original"), ("--media-only", "--audio", "stock")]:
            cmd = self.invoke(*args, inspect=inspect)
            self.assertNotIn("--mod", cmd)
            self.assertNotIn("--pack", cmd)
            self.assertNotIn("--asset-pack", cmd)
            self.assertFalse(cmd[cmd.index("--mods-dir") + 1].exists())

    def test_conflicting_media_and_missing_pack_stop_before_launch(self):
        for args in [
            ("--control", "raw", "--audio", "banks"),
            ("--control", "raw", "--", "--pack", "extra.pk4"),
            ("--media-only", "--audio", "stock", "--bank", "bgm"),
            ("--addon", "illustrated-items", "--addon", "faithful-items"),
            ("--opening-tier", "1440"),
            ("--media-only", "--movie", "faithful"),
        ]:
            with (
                self.subTest(args=args),
                redirect_stderr(StringIO()),
                self.assertRaises(SystemExit),
                patch.object(launch.subprocess, "run") as process,
            ):
                launch.main(["--root", str(self.root), "--disc", "game.cue", *args])
            process.assert_not_called()

    def test_xa_granularity_and_movie_tier(self):
        import json

        folder = self.root / "audio/packs/xa"
        folder.mkdir(parents=True)
        rows = []
        for group in ("movie", "magic", "voice"):
            path = folder / f"xa-{group}-01.pk4"
            write_pack(path, {"media/xa/pcm16-v1": b"1\n"})
            rows.append(
                {
                    "file": path.name,
                    "group": group,
                    "bytes": path.stat().st_size,
                    "sha256": launch.mix.digest(path),
                }
            )
        (folder / "index.json").write_text(json.dumps({"version": 1, "packs": rows}))
        movies = self.root / "movies"
        movies.mkdir()
        write_pack(
            movies / "detail.pk4",
            {f"media/movies/opening{k}.mpg": b"test" for k in ("", "-720", "-1440")},
        )
        cmd = self.invoke(
            *self.base,
            "--audio",
            "xa",
            "--xa",
            "movie",
            "--xa",
            "xa-movie-01",
            "--xa",
            "xa-voice-01",
            "--movie",
            "detail",
            "--opening-tier",
            "720",
            "--audio-character",
            "warm",
            "--low-pass",
            "off",
        )
        self.assertEqual(
            [cmd[i + 1].name for i, arg in enumerate(cmd) if arg == "--pack"],
            ["xa-movie-01.pk4", "xa-voice-01.pk4", "detail.pk4"],
        )
        self.assertIn("audio.character=warm", cmd)
        self.assertIn("audio.low_pass=false", cmd)
        self.assertIn("qol.skip_logo=false", cmd)
        self.assertEqual(cmd[cmd.index("--opening-tier") + 1], "720")
        (folder / "xa-movie-01.pk4").write_bytes(b"bad")
        with redirect_stderr(StringIO()), self.assertRaises(SystemExit):
            self.invoke(*self.base, "--audio", "xa")

    def test_bank_and_score_merge_once_and_clean_up(self):
        import hashlib
        import json
        import tomllib

        folder = self.root / "audio/packs/banks"
        (folder / "by-bank").mkdir(parents=True)
        banks = {}

        def pack(path, target, n, filename):
            manifest = f'[[entries]]\narchive="{target}"\nentry={n}\nfile="{filename}"\nsha256="{"0" * 64}"\n'
            write_pack(
                path, {"assets/entries.toml": manifest.encode(), filename: b"data"}
            )

        for n in (1, 2):
            name = f"bgm_0{n}"
            bank = banks[name] = {
                "changed": 1,
                "pack": f"by-bank/{name}.pk4",
                "archive": "BIN/BGM/TEST.EMI",
                "entry": n,
                "source_sha256": "0" * 64,
                "output_sha256": hashlib.sha256(b"data").hexdigest(),
                "bytes": 4,
            }
            pack(folder / bank["pack"], bank["archive"], n, f"assets/banks/{name}.vb")
        (folder / "index.json").write_text(
            json.dumps({"version": 1, "banks": banks, "changed_banks": 2})
        )
        score = self.root / "score.pk4"
        pack(score, "BIN/BGM/TEST.EMI", 0, "assets/music/test.sep")
        terrain = self.root / "AREA024.pk4"
        pack(
            terrain,
            "BIN/WORLD00/AREA024.EMI",
            13,
            "assets/entries/bin/world00/area024.emi/13.bin",
        )

        def inspect(cmd, check):
            self.assertEqual(cmd.count("--asset-pack"), 1)
            with ZipFile(cmd[cmd.index("--asset-pack") + 1]) as z:
                rows = tomllib.loads(z.read("assets/entries.toml").decode())["entries"]
                self.assertEqual({row["entry"] for row in rows}, {0, 1, 2, 13})
                self.assertEqual(
                    z.read("assets/entries/bin/world00/area024.emi/13.bin"), b"data"
                )

        args = [
            *self.base,
            "--bank",
            "bgm",
            "--bank",
            "bgm_01",
            "--score",
            str(score),
            "--asset-file",
            str(terrain),
        ]
        cmd = self.invoke(*args, inspect=inspect)
        self.assertFalse(cmd[cmd.index("--asset-pack") + 1].exists())
        pack(score, "BIN/BGM/TEST.EMI", 2, "assets/music/test.sep")
        with redirect_stderr(StringIO()), self.assertRaises(SystemExit):
            self.invoke(*args)

    def test_asset_file_is_isolated_and_validated_before_launch(self):
        area = self.root / "AREA024.pk4"
        filename = "assets/entries/bin/world00/area024.emi/13.bin"

        def pack(name):
            manifest = f'[[entries]]\narchive="BIN/WORLD00/AREA024.EMI"\nentry=13\nfile="{name}"\nsha256="{"0" * 64}"\n'
            write_pack(area, {"assets/entries.toml": manifest.encode(), name: b"field"})

        pack(filename)
        edit = ["--asset-file", str(area)]
        cmd = self.invoke("--media-only", *edit)
        self.assertEqual(cmd[cmd.index("--asset-pack") + 1], area)
        self.assertNotIn("--mod", cmd)
        self.assertTrue(area.is_file())
        for flags in [
            ["--control", "original", *edit],
            [*self.base, *edit, *edit],
            [*self.base, *edit, "--", "--vanilla"],
            [*self.base, *edit, "--", "--asset-pack", "other.pk4"],
        ]:
            with (
                self.subTest(flags=flags),
                redirect_stderr(StringIO()),
                self.assertRaises(SystemExit),
            ):
                self.invoke(*flags)
        for invalid in [
            filename.replace("13.bin", "12.bin"),
            "assets/../13.bin",
            "assets/music/test.sep",
        ]:
            pack(invalid)
            with (
                self.subTest(name=invalid),
                redirect_stderr(StringIO()),
                self.assertRaises(SystemExit),
            ):
                self.invoke(*self.base, *edit)

    def test_asset_catalog_survives_multi_area_merge_and_checks_payload(self):
        import hashlib

        def pack(area, content):
            archive = f"BIN/WORLD00/AREA{area:03}.EMI"
            filename = f"assets/entries/{archive.lower()}/13.bin"
            manifest = f'[[entries]]\narchive="{archive}"\nentry=13\nfile="{filename}"\nsha256="{"0" * 64}"\n'
            row = {
                "archive": archive.lower(),
                "entry": 13,
                "type": 0,
                "address": 0x80104000,
                "size": 4,
                "sha256": "0" * 64,
                "replacement_size": 4,
                "replacement_sha256": hashlib.sha256(b"edit").hexdigest(),
                "file": filename,
            }
            catalog = {"version": 1, "disc": "SLUS_004.22", "entries": [row]}
            target = self.root / f"field-{area}.pk4"
            write_pack(
                target,
                {
                    "assets/entries.toml": manifest.encode(),
                    "assets/catalog.json": json.dumps(catalog).encode(),
                    filename: content,
                },
            )
            return str(target)

        def inspect(cmd, check):
            self.assertEqual(cmd.count("--asset-pack"), 1)
            with ZipFile(cmd[cmd.index("--asset-pack") + 1]) as merged:
                catalog = json.loads(merged.read("assets/catalog.json"))
                self.assertEqual(len(catalog["entries"]), 2)
                for row in catalog["entries"]:
                    self.assertEqual(merged.read(row["file"]), b"edit")

        args = ["--asset-file", pack(24, b"edit"), "--asset-file", pack(25, b"edit")]
        self.invoke(*self.base, *args, inspect=inspect)
        pack(25, b"oops")
        with redirect_stderr(StringIO()), self.assertRaises(SystemExit):
            self.invoke(*self.base, *args)
