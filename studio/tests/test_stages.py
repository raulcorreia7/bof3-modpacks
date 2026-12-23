"""Use the same stage planner for a first import, a partial build and a full release."""

import io
import json
import os
import sys
import tempfile
import unittest
from contextlib import chdir, redirect_stderr, redirect_stdout
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

from .. import __main__, gallery, pipeline
from ..artwork import panels
from ..processing import networks
from ..project import config, intake
from ..rendering import casts, clips, draw_stream, routes


class StageTests(unittest.TestCase):
    def setUp(self):
        area = tempfile.TemporaryDirectory()
        self.addCleanup(area.cleanup)
        self.root = Path(area.name).resolve() / "My game"
        self.build = self.root.with_name("My game-build")
        self.validation = self.build / "validation"

    def write(self, name, data):
        target = self.root / name
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(json.dumps(data))

    def fake_process(self, command, **options):
        step = command[3:]
        if step[0] in pipeline.GENERATED:
            dest = Path(step[pipeline.GENERATED[step[0]]])
            dest.mkdir()
            (dest / "generated").write_text(step[0])

    def execute(self, *args, invoke=None):
        argv = ["pipeline", *args, "--root", str(self.root)]
        output = io.StringIO()
        self.errors = io.StringIO()
        with (
            patch.object(sys, "argv", argv),
            patch.object(
                pipeline.subprocess, "run", side_effect=invoke or self.fake_process
            ) as process,
            redirect_stdout(output),
            redirect_stderr(self.errors),
        ):
            pipeline.main()
        return output.getvalue(), process.call_args_list

    def managed(self):
        project = config.initial("Test game")
        self.write("studio.json", project)
        return project

    def test_managed_build_ownership_and_selection(self):
        project = self.managed()
        self.write("originals/textures.json", [])
        private = self.root / ".studio/build"
        args = ("artwork", "--asset", "lighting")
        self.execute(*args, "--dry-run")
        self.assertFalse(private.exists())
        self.execute(*args)
        self.assertTrue((private / "validation/lamps/generated").is_file())
        self.assertEqual(
            (private / ".studio-project").read_text().strip(), project["id"]
        )
        self.assertFalse(self.build.exists())
        self.execute(*args, "--build", str(self.build))
        self.execute(*args, "--build", str(self.build))
        self.assertTrue((self.validation / "emitters/generated").is_file())
        self.managed()
        with self.assertRaises(SystemExit):
            self.execute(*args, "--build", str(self.build))
        self.assertIn("different project", self.errors.getvalue())

    def test_managed_textures_ignore_implicit_legacy_releases(self):
        project = self.managed()
        private = self.root / ".studio/build"
        for folder in (self.build, private):
            (folder / "base/packs").mkdir(parents=True)
        with self.assertRaises(SystemExit):
            self.execute("textures", "--edition", "faithful", "--dry-run")
        self.assertIn("Unknown build owner", self.errors.getvalue())
        (private / ".studio-project").write_text(project["id"])
        text, calls = self.execute("textures", "--edition", "faithful", "--dry-run")
        self.assertIn("-m studio base", text)
        self.assertIn("-m studio supplement", text)
        self.assertNotIn("-m studio build", text)
        self.assertEqual(len(calls), 0)
        self.assertIn("catalog/assets.jsonl", self.errors.getvalue())
        with self.assertRaisesRegex(FileNotFoundError, "catalog/assets.jsonl"):
            self.execute("textures", "--edition", "faithful")

    def test_custom_source_and_neural_inputs_are_independently_selected(self):
        self.managed()
        release = self.root.parent / "reviewed release"
        for name in (
            "sources.json",
            "editions/faithful/packs/catalog.json",
            "editions/faithful/packs/SHA256SUMS.txt",
        ):
            self.write(release / name, {})
        checkout = self.root.parent / "model loader"
        models = self.root.parent / "models"
        args = (
            "textures",
            "--source",
            str(release),
            "--comfy",
            str(checkout),
            "--models",
            str(models),
            "--comfy-python",
            sys.executable,
        )
        with patch.dict(
            os.environ,
            {
                "COMFYUI": "/other",
                "UPSCALE_MODELS": "/other",
                "COMFY_PYTHON": "missing",
            },
        ):
            _, calls = self.execute(*args, "--edition", "revamp")
            self.assertEqual(
                [c.args[0][3] for c in calls], ["seed", "revamp", "navigation"]
            )
            with self.assertRaisesRegex(FileNotFoundError, "RealESRGAN"):
                self.execute(*args, "--edition", "rework")
            self.write(checkout / "folder_paths.py", {})
            for name in ("anime", "ultralite"):
                self.write(models / networks.MODELS[name], {})
            _, calls = self.execute(*args, "--edition", "rework")
        env = calls[1].kwargs["env"]
        self.assertEqual(calls[1].args[0][0], sys.executable)
        self.assertEqual(env["COMFYUI"], str(checkout))
        self.assertEqual(env["UPSCALE_MODELS"], str(models))

    def test_explicit_extract_paths_supersede_environment_before_cwd_change(self):
        self.managed()
        folder = self.root.parent
        self.write(folder / "game copy.cue", {})
        self.write(folder / "other library.so", {})
        stale = {
            k: "missing"
            for k in ("REMASTER_CLI", "BOF3_TOOL", "BOF3_BINARY", "BOF3_DISC")
        }
        with chdir(folder), patch.dict(os.environ, stale):
            _, calls = self.execute(
                "extract",
                "--disc",
                "game copy.cue",
                "--tool",
                sys.executable,
                "--extractor",
                sys.executable,
                "--ffi",
                "other library.so",
                "--enhanced-root",
                "renderer source",
                "--binary",
                "renderer/bin/game",
            )
        self.assertEqual(len(calls), 2)
        for call in calls:
            cmd = call.args[0]
            self.assertEqual(cmd[cmd.index("-i") + 1], str(folder / "game copy.cue"))
            self.assertEqual(
                cmd[-4:],
                [
                    "--bof3-bin",
                    sys.executable,
                    "--bof3-ffi",
                    str(folder / "other library.so"),
                ],
            )
            env = call.kwargs["env"]
            self.assertEqual(env["BOF3_ENHANCED_ROOT"], str(folder / "renderer source"))
            self.assertEqual(env["BOF3_BINARY"], str(folder / "renderer/bin/game"))
            self.assertEqual(env["REMASTER_CLI"], sys.executable)

    def test_managed_disc_is_verified_and_used_without_reimport(self):
        project = self.managed()
        tree = self.root.parent / "game files"
        for name in ("SLUS_004.22", "BIN/BMAGIC/MAGIC093.EMI"):
            self.write(tree / name, {})
        project["source"] = intake.install(self.root, tree)
        config.save(self.root, project)
        with patch.dict(os.environ, {"BOF3_DISC": "/unused.cue"}):
            _, calls = self.execute("disc")
            self.assertEqual(len(calls), 0)
            _, calls = self.execute("extract", "--extractor", sys.executable)
            self.assertEqual(
                calls[0].kwargs["env"]["BOF3_DISC"], str(self.root / "disc")
            )
        with self.assertRaises(ValueError):
            (self.root / "disc/SLUS_004.22").write_bytes(b"edited")
            self.execute("disc")

    def test_project_keeps_private_routes_and_cast_digest(self):
        self.managed()
        old = self.root.parent / "legacy"
        self.write(old / "fixture.txt", "old")
        route = SimpleNamespace(flat="fresh")
        tool = {"load": lambda path: route, "ROUTES_DIR": old}
        with (
            patch.dict(os.environ, {"BOF3_MODPACKS_ROOT": str(self.root)}, clear=True),
            patch.object(routes, "ROUTES", old),
            patch.object(routes, "_route_tool", return_value=tool),
        ):
            result = routes.ensure_route("fixture")
        self.assertEqual(result, self.root / ".studio/build/routes/fixture.txt")
        self.assertEqual(result.read_text(), "fresh")
        self.write("disc/SLUS_004.22", "game")
        self.write("game", {})
        self.write("game.so", {})
        args = SimpleNamespace(
            binary=self.root / "game", disc=self.root / "disc", work=self.root
        )
        casts.validate_fixture(args, "route")
        self.write("disc/SLUS_004.22", "changed")
        with self.assertRaisesRegex(ValueError, "Changed replay inputs"):
            casts.validate_fixture(args, "route")

    def test_all_stages_dry_run_with_nonstandard_paths_and_no_local_assets(self):
        self.managed()
        custom = self.root.parent / "unavailable software"
        options = ["--build", str(self.build), "--dry-run"]
        for name in (
            "disc",
            "binary",
            "extractor",
            "tool",
            "comfy",
            "models",
            "comfy-python",
            "enhanced-root",
        ):
            options.extend(("--" + name, str(custom / name)))
        for stage in pipeline.STAGES:
            with self.subTest(stage=stage):
                text, calls = self.execute(stage, *options)
                self.assertEqual(len(calls), 0)
                if stage == "textures":
                    self.assertEqual(text.count("-m studio revamp "), 19)
                    for file in networks.MODELS.values():
                        self.assertIn(file, self.errors.getvalue())
        self.assertEqual([p.name for p in self.root.iterdir()], ["studio.json"])
        self.assertFalse(self.build.exists())
        self.assertFalse(custom.exists())

    def test_catalog_matches_the_desktop_stage_and_group_options(self):
        rows = pipeline.CATALOG["stages"]
        self.assertEqual(len(pipeline.STAGES), len(rows))
        self.assertTrue(all(row["label"] and row["description"] for row in rows))
        self.assertEqual(
            set(pipeline.ASSETS),
            {"lettering", "portraits", "lighting", "spells", "icons"},
        )

    def test_project_listening_requires_completed_audio_and_preserves_edits(self):
        self.managed()
        with self.assertRaisesRegex(FileNotFoundError, "audio/masters/index"):
            self.execute("listening")
        self.write("audio/masters/index.json", {})
        self.write("audio/tracks.js", {})
        with patch.object(pipeline.shutil, "which", return_value="ffmpeg"):
            _, calls = self.execute("listening")
            self.assertIn("--listening", calls[0].args[0])
            self.assertEqual(calls[0].args[0][3], "audio_trials")
            self.execute("listening")
            self.write("listening/generated", "my personal version")
            with self.assertRaisesRegex(FileExistsError, "Preserving edited"):
                self.execute("listening")
            plan, _ = self.execute(
                "listening",
                "--dry-run",
                "--comfy",
                str(self.root / "offline/ComfyUI"),
                "--audio-models",
                str(self.root / "my samples"),
                "--audio-vae",
                str(self.root / "codec"),
            )
        self.assertIn("my samples", plan)
        self.assertIn("codec", plan)
        self.assertIn("mp.rnnn", self.errors.getvalue())
        self.assertIn("vae_sa3.py", self.errors.getvalue())

    def test_movie_and_workflows_use_models_only_when_requested(self):
        self.managed()
        self.write("work/t2-prepared/fmv/capcom30.mkv", {})
        self.write("catalog/capcom30.webm", {})
        self.write("originals/textures.json", {})
        self.write("software/folder_paths.py", {})
        options = [
            "--comfy",
            str(self.root / "software"),
            "--comfy-python",
            "test-python",
            "--models",
            str(self.root / "local models"),
        ]
        with patch.object(pipeline.shutil, "which", return_value="tool"):
            _, calls = self.execute("movies", *options)
            self.assertEqual(calls[0].args[0][0], sys.executable)
            with self.assertRaisesRegex(FileNotFoundError, "anime_6B"):
                self.execute("movies", "--anime", *options)
            self.write("local models/" + networks.MODELS["anime"], {})
            for args in (("movies", "--anime"), ("workflows",)):
                _, calls = self.execute(*args, *options)
                command = calls[0].args[0]
                self.assertEqual(command[0], "test-python")
                self.assertEqual(command[3], args[0])
                self.assertTrue((self.root / args[0] / "generated").is_file())
            self.assertIn(str(self.root / "local models"), command)

    def test_each_published_stage_refreshes_installed_browser_catalog(self):
        self.write("app/.rune-studio", {})
        for stage in (
            "catalog",
            "audio",
            "workflows",
            "listening",
            "movies",
            "draw_stream",
            "refresh",
        ):
            with self.subTest(stage=stage):
                plan, calls = self.execute(stage, "--dry-run")
                self.assertEqual(len(calls), 0)
                self.assertIn("-m studio app --catalog-only", plan.splitlines()[-1])

    def test_status_never_creates_missing_project(self):
        text, calls = self.execute("--json")
        report = json.loads(text)
        self.assertIn("gallery.json", report["missing"])
        self.assertEqual(report["counts"]["editions"], 0)
        self.assertEqual(len(calls), 0)
        self.assertFalse(self.root.exists())

    def test_partial_release_excludes_profiles_and_non_direct_capture(self):
        self.write(
            "editions/faithful/packs/catalog.json",
            {"packs": [{"textures": ["a", "b"]}, {"textures": []}]},
        )
        self.write("frames/index.json", [{"count": 10}, {"count": 3}])
        self.write(
            "casts/index.json",
            {
                "casts": [
                    {"proof": "action", "variants": {"original": "a", "revamp": "b"}},
                    {},
                ]
            },
        )
        result = pipeline.status(self.root)["counts"]
        self.assertEqual(result["texture_packs"], 1)
        self.assertEqual(result["texture_keys"], 2)
        self.assertEqual(result["animation_steps"], 13)
        self.assertEqual(result["direct_casts"], 1)
        self.assertEqual(result["paired_clips"], 1)
        self.write("addons/faithful-items.pk4", {})
        _, calls = self.execute("compare")
        self.assertEqual(
            [c.args[0][3] for c in calls], ["fields", "story", "widescreen"]
        )
        for call in calls[:2]:
            command = call.args[0]
            self.assertIn("original", command)
            self.assertIn("faithful", command)
            self.assertNotIn("rework", command)
            self.assertNotIn("--items", command)
        self.write("editions/revamp/packs/catalog.json", {"packs": []})
        _, calls = self.execute("compare")
        self.assertIn("--items", calls[1].args[0])

    def test_new_build_and_explicit_release(self):
        text, calls = self.execute("textures", "--edition", "faithful", "--dry-run")
        self.assertIn("-m studio base", text)
        self.assertIn("-m studio supplement", text)
        self.assertIn("--apply --extra-directory", text)
        self.assertFalse(self.build.exists())
        self.assertEqual(len(calls), 0)
        self.write("frames/index.json", [])
        with patch.dict(os.environ, {"COMFY_PYTHON": "render-python"}):
            _, calls = self.execute(
                "textures",
                "--source",
                str(self.root.parent / "release"),
                "--edition",
                "revamp",
                "--edition",
                "bicubic",
                "--edition",
                "revamp",
                "--jobs",
                "2",
            )
        commands = [c.args[0] for c in calls]
        self.assertEqual(
            [c[3] for c in commands],
            ["seed", "revamp", "revamp", "sprites", "sprites", "navigation"],
        )
        self.assertEqual(commands[0][0], sys.executable)
        self.assertEqual(commands[1][0], "render-python")
        self.assertEqual(commands[-3][-2:], ["--workers", "2"])
        self.assertEqual(
            commands[-2][-4:], ["revamp", "--deduplicate", "--workers", "2"]
        )
        for call in calls:
            self.assertTrue(call.kwargs["check"])
            self.assertEqual(call.kwargs["env"]["BOF3_MODPACKS_ROOT"], str(self.root))

    def test_faithful_model_base_uses_configured_python_and_keeps_supplement(self):
        with patch.dict(os.environ, {"COMFY_PYTHON": "render-python"}):
            _, calls = self.execute(
                "textures", "--faithful-model", "--edition", "faithful"
            )
        commands = [c.args[0] for c in calls]
        self.assertEqual(
            [command[3] for command in commands],
            ["base", "supplement", "navigation"],
        )
        self.assertEqual(commands[0][0], "render-python")
        self.assertEqual(commands[0][3:], ["base", str(self.root), "--faithful-model"])
        self.assertEqual(commands[1][0], sys.executable)
        self.assertNotIn("--faithful-model", commands[1])

    def test_faithful_model_rejects_source_and_other_stages(self):
        with self.assertRaises(SystemExit):
            self.execute(
                "textures",
                "--faithful-model",
                "--source",
                str(self.root.parent / "release"),
            )
        self.assertIn("--faithful-model", self.errors.getvalue())
        for stage in pipeline.STAGES:
            if stage == "textures":
                continue
            with self.subTest(stage=stage), self.assertRaises(SystemExit):
                self.execute(stage, "--faithful-model")
            self.assertIn("--faithful-model", self.errors.getvalue())

    def test_faithful_model_does_not_rebuild_an_existing_faithful_catalog(self):
        self.write("editions/faithful/packs/catalog.json", {"packs": []})
        with self.assertRaises(SystemExit):
            self.execute("textures", "--faithful-model")
        self.assertIn("fresh project", self.errors.getvalue())

    def test_batch_keeps_sprite_editions_independent_with_one_source_scan(self):
        self.write("frames/index.json", [])
        for name in ("revamp", "hd", "anime", "bicubic"):
            self.write(f"editions/{name}/packs/catalog.json", {"packs": []})
        text, calls = self.execute(
            "textures",
            "--dry-run",
            "--edition",
            "revamp",
            "--edition",
            "hd",
            "--edition",
            "anime",
            "--edition",
            "bicubic",
            "--models",
            str(self.root / "missing"),
        )
        self.assertEqual(text.count("-m studio sprites "), 2)
        self.assertIn("revamp hd anime --workers 3", text)
        self.assertIn("revamp hd anime --deduplicate", text)
        self.assertIn(networks.MODELS["anime"], self.errors.getvalue())
        self.assertEqual(len(calls), 0)

    def test_actor_render_limits_workers_and_uses_verified_publication(self):
        self.write("editions/faithful/packs/catalog.json", {"packs": []})
        _, calls = self.execute("actors", "--jobs", "2")
        commands = [c.args[0][3:] for c in calls]
        self.assertEqual(
            [cmd[1] for cmd in commands if cmd[0] == "character_stage"],
            ["prepare", "render", "publish"],
        )
        self.assertEqual(commands[-3][-2:], ["--jobs", "2"])
        self.assertNotIn("--jobs", commands[-2])
        self.assertEqual(commands[-1], ["navigation", str(self.root)])

    def test_separate_build_directory(self):
        for path in (self.root, self.root / "build", self.root.parent):
            with self.subTest(path=path), self.assertRaises(SystemExit):
                self.execute("verify", "--build", str(path))

    def test_editor_catalogs_are_repeatable_and_the_codec_is_optional(self):
        self.write(
            "data/index.json", {"tables": [{"fields": [{}, {}], "rows": [{}, {}]}]}
        )
        self.write(
            "dialogue/index.json",
            {
                "banks": [
                    {"messages": [{"editable": True}, {"editable": False}]},
                    {"messages": []},
                ]
            },
        )
        counts = pipeline.status(self.root)["counts"]
        self.assertEqual(counts["game_records"], 2)
        self.assertEqual(counts["editable_values"], 4)
        self.assertEqual(counts["dialogue_banks"], 2)
        self.assertEqual(counts["messages"], 2)
        self.assertEqual(counts["editable_messages"], 1)
        with patch.object(pipeline.paths, "bof3_tool", return_value="bof3"):
            _, calls = self.execute("catalog")
        self.assertEqual(calls[0].args[0][3:], ["disc", str(self.root)])
        self.assertIn(
            ["dialogue", "refresh", str(self.root)], [c.args[0][3:] for c in calls]
        )
        with patch.object(pipeline.paths, "bof3_tool", return_value=None):
            _, calls = self.execute("catalog")
        self.assertNotIn("dialogue", [c.args[0][3] for c in calls])
        self.assertIn("game_data", [c.args[0][3] for c in calls])
        self.assertIn(
            ["music", str(self.root), str(self.root / "music"), "--index-only"],
            [c.args[0][3:] for c in calls],
        )

    def test_remastering_never_replaces_recordings(self):
        _, calls = self.execute("apply")
        self.assertEqual(calls[-1].args[0][-1], "--art-only")
        _, calls = self.execute("spells")
        commands = [c.args[0] for c in calls]
        steps = [cmd[3] for cmd in commands]
        self.assertLess(steps.index("spell_draws"), steps.index("extend"))
        self.assertLess(steps.index("install"), steps.index("clips"))
        self.assertEqual(steps[-4:], ["clips", "cast_media", "effects", "navigation"])
        self.assertIn("--direct", commands[0])
        self.assertEqual(commands[-2][-1], commands[-3][5])

    def test_prepared_release_can_reopen_its_own_map_index(self):
        release = self.root.parent / "release"
        self.assertEqual(gallery.map_index(self.root, release), [])
        rows = [{"area": "area000", "packs": ["faithful-woods-01.pk4"]}]
        (release / "maps").mkdir(parents=True)
        (release / "map-packs.json").write_text(json.dumps(rows))
        self.assertEqual(gallery.map_index(self.root, release), rows)
        self.assertEqual(gallery.map_index(self.root, self.root / "absent"), rows)
        self.write("maps/index.json", [{"area": "area000", "layers": 2}])
        self.assertEqual(gallery.map_index(self.root, release)[0]["layers"], 2)

    def test_actor_import_resumes_after_partial_publication(self):
        for name in ("heroes", "forms"):
            self.write(f"editions/faithful/packs/faithful-{name}-01.pk4", {})
            _, calls = self.execute("actors")
            self.assertTrue(calls)

    def test_actor_import_skips_already_owned_cells(self):
        for name in ("heroes", "forms", "enemies"):
            self.write(f"editions/faithful/packs/faithful-{name}-01.pk4", {})
        _, calls = self.execute("actors")
        self.assertEqual(len(calls), 0)

    def test_public_commands_and_supplement_before_derived_editions(self):
        commands = sum(__main__.STAGES.values(), ())
        for stage in ("supplement", "extra", "disc", "duplicates", "draw_stream"):
            self.assertEqual(commands.count(stage), 1)
        _, calls = self.execute("textures", "--edition", "revamp")
        self.assertEqual(
            [c.args[0][3] for c in calls],
            ["base", "supplement", "revamp", "navigation"],
        )
        self.assertEqual(
            calls[1].args[0][4:],
            [
                str(self.root),
                str(self.validation / "supplement"),
                "--apply",
                "--extra-directory",
                str(self.validation / "supplement-extra"),
            ],
        )
        self.write(
            "editions/faithful/packs/catalog.json",
            {"packs": [{"textures": ["k"] * 48040}]},
        )
        _, calls = self.execute("textures", "--edition", "faithful")
        self.assertEqual([c.args[0][3] for c in calls], ["supplement", "navigation"])
        self.write("editions/faithful/packs/faithful-landmarks-02.pk4", {})
        _, calls = self.execute("textures", "--edition", "faithful")
        self.assertEqual(len(calls), 0)

    def test_optional_project_uses_separate_directory(self):
        for _ in range(2):
            _, calls = self.execute(
                "extra", "--edition", "revamp", "--edition", "revamp"
            )
            command = calls[0].args[0][3:]
            self.assertEqual(
                command[:2], ["extra", str(self.validation / "supplement-extra")]
            )
            self.assertEqual(command[3:], ["--edition", "revamp"])
        self.assertTrue((self.build / "extra/generated").is_file())
        self.assertFalse(self.root.exists())

    def test_refresh_protects_unmanaged_previews_and_only_updates_existing_app(self):
        self.write("originals/textures.json", [])
        self.write("maps/index.json", [])
        self.write("palettes/user-edit.json", {"color": "white"})
        _, calls = self.execute("refresh")
        self.assertEqual(
            [c.args[0][3] for c in calls],
            ["brightmaps", "materials", "surface", "bindings", "duplicates", "gallery"],
        )
        self.write("app/.rune-studio", "revision")
        _, calls = self.execute("refresh")
        self.assertEqual(
            calls[-1].args[0][3:], ["app", "--catalog-only", "--root", str(self.root)]
        )
        self.assertEqual(
            calls[-4].args[0][3:],
            ["bindings", str(self.root), "--validation", str(self.validation)],
        )
        self.assertTrue((self.root / "palettes/user-edit.json").is_file())

    def test_relief_reads_the_same_batch_and_protects_manual_edits(self):
        self.write("originals/textures.json", [])
        self.write("maps/index.json", [])
        self.write("palettes/local.json", {})
        _, calls = self.execute("refresh", "--jobs", "4")
        steps = {c.args[0][3]: c.args[0][4:] for c in calls}
        staged = steps["materials"][-1]
        self.assertNotEqual(staged, str(self.root / "materials"))
        self.assertEqual(
            steps["surface"][2:], ["--all", "--materials", staged, "--jobs", "4"]
        )
        metadata = self.root / pipeline.MANIFEST
        saved = metadata.read_bytes()
        self.write("relief/edit.json", {"custom": 7})
        with self.assertRaisesRegex(FileExistsError, "relief"):
            self.execute("refresh")
        self.assertEqual(metadata.read_bytes(), saved)
        self.assertEqual((self.root / "materials/generated").read_text(), "materials")
        self.assertTrue((self.root / "relief/edit.json").is_file())

    def test_relief_can_use_unmanaged_pbr_inputs(self):
        self.write("maps/index.json", [])
        self.write("palettes/local.json", {})
        self.write("materials/area044.glb", "local")
        _, calls = self.execute("refresh")
        steps = {c.args[0][3]: c.args[0][4:] for c in calls}
        self.assertNotIn("materials", steps)
        self.assertEqual(steps["surface"][4], str(self.root / "materials"))
        self.assertEqual((self.root / "materials/area044.glb").read_text(), '"local"')

    def test_asset_order_and_independent_edition_finishes(self):
        for name in ("faithful", "revamp", "rework"):
            self.write(f"editions/{name}/packs/catalog.json", {"packs": []})
        options = ("--asset", "icons", "--asset", "lettering", "--asset", "icons")
        _, calls = self.execute("artwork", *options)
        steps = [c.args[0][3:] for c in calls]
        self.assertEqual(
            [s[0] for s in steps],
            ["font_fidelity", "typeface", "icon_fidelity", "icon_fidelity"],
        )
        self.assertEqual(steps[2][3:], ["--refine", "--compare"])
        self.assertEqual(steps[3][3:], ["--compare"])
        _, calls = self.execute("apply", *options)
        steps = [c.args[0][3:] for c in calls]
        self.assertEqual(
            [(Path(step[2]).parent.name, *step[3:]) for step in steps[:-1]],
            [
                ("font-finish", "revamp"),
                ("typeface", "rework"),
                ("icon-fidelity", "revamp"),
                ("icon-repaint", "rework"),
            ],
        )
        self.assertEqual(steps[-1][-1], "--art-only")
        _, calls = self.execute(
            "apply", "--asset", "portraits", "--asset", "lighting", "--asset", "spells"
        )
        self.assertEqual(
            [c.args[0][6:] for c in calls],
            [
                ["rework"],
                ["faithful", "revamp", "rework"],
                ["faithful", "revamp", "rework"],
                ["revamp"],
            ],
        )
        with self.assertRaises(SystemExit):
            self.execute("refresh", "--asset", "icons")

    def test_lettering_only_preserves_shared_panel_digits(self):
        self.write("editions/revamp/packs/catalog.json", {"packs": []})
        edits = self.validation / "font-finish/edits"
        shared = next(iter(panels.PANELS))
        for folder in (edits, edits / "coverage"):
            folder.mkdir(parents=True)
            (folder / f"{shared}.png").write_bytes(b"digit")
            (folder / "glyph.png").write_bytes(b"glyph")

        def check(command, **kwargs):
            source = Path(command[5])
            for folder in (source, source / "coverage"):
                self.assertFalse((folder / f"{shared}.png").exists())
                self.assertEqual((folder / "glyph.png").read_bytes(), b"glyph")

        _, calls = self.execute("apply", "--asset", "lettering", invoke=check)
        self.assertEqual(len(calls), 1)
        self.assertTrue((edits / f"{shared}.png").is_file())

    def test_generation_protects_edits_and_unmanaged_folders(self):
        self.execute("artwork", "--asset", "lighting")
        self.execute("artwork", "--asset", "lighting")
        lamps = self.validation / "lamps/generated"
        lamps.write_text("manual edit")
        with self.assertRaisesRegex(FileExistsError, "Preserving"):
            self.execute("artwork", "--asset", "lighting")
        self.assertEqual(lamps.read_text(), "manual edit")
        self.execute("artwork", "--asset", "icons")
        self.assertEqual(lamps.read_text(), "manual edit")
        unmanaged = self.validation / "portraits"
        unmanaged.mkdir()
        (unmanaged / "extra").write_text("outside")
        with self.assertRaisesRegex(FileExistsError, "Preserving"):
            self.execute("artwork", "--asset", "portraits")
        self.assertEqual((unmanaged / "extra").read_text(), "outside")

    def test_failed_generation_does_not_replace_an_earlier_output(self):
        self.execute("artwork", "--asset", "lighting")
        initial = (self.validation / pipeline.MANIFEST).read_bytes()

        def fail(command, **kwargs):
            if command[3] == "emitters":
                raise OSError("second command failed")
            self.fake_process(command)
            (Path(command[5]) / "generated").write_text("candidate")

        with self.assertRaisesRegex(OSError, "second command"):
            self.execute("artwork", "--asset", "lighting", invoke=fail)
        self.assertEqual((self.validation / "lamps/generated").read_text(), "lamps")
        self.assertEqual((self.validation / pipeline.MANIFEST).read_bytes(), initial)

    def test_edit_during_generation_cancels_the_swap(self):
        self.execute("artwork", "--asset", "lighting")
        lamps = self.validation / "lamps/generated"

        def edit(command, **kwargs):
            self.fake_process(command)
            if command[3] == "emitters":
                lamps.write_text("updated while running")

        with self.assertRaisesRegex(FileExistsError, "Preserving"):
            self.execute("artwork", "--asset", "lighting", invoke=edit)
        self.assertEqual(lamps.read_text(), "updated while running")

    def test_failed_manifest_publication_restores_previous_output(self):
        self.execute("artwork", "--asset", "lighting")
        marker = self.validation / pipeline.MANIFEST
        initial = marker.read_bytes()
        rename = Path.rename

        def fail(source, target):
            if source.name == pipeline.MANIFEST and target == marker:
                raise OSError("manifest rename failed")
            return rename(source, target)

        def fresh(command, **kwargs):
            self.fake_process(command)
            (Path(command[5]) / "generated").write_text("candidate")

        with (
            patch.object(Path, "rename", fail),
            self.assertRaisesRegex(OSError, "manifest rename failed"),
        ):
            self.execute("artwork", "--asset", "lighting", invoke=fresh)
        self.assertEqual(marker.read_bytes(), initial)
        for folder in ("lamps", "emitters"):
            self.assertEqual(
                (self.validation / folder / "generated").read_text(), folder
            )

    def test_spell_stage_reuses_owned_draws_and_still_publishes_evidence(self):
        self.write("editions/faithful/packs/faithful-spells-01.pk4", {})
        for path in ("direct-casts/draws/index.json", "spells/index.json"):
            target = self.validation / path
            target.parent.mkdir(parents=True)
            target.write_text("{}")
        _, calls = self.execute("spells")
        steps = [c.args[0][3:] for c in calls]
        self.assertEqual(
            [s[0] for s in steps],
            [
                "fields",
                "casts",
                "spell_finish",
                "install",
                "clips",
                "cast_media",
                "effects",
                "navigation",
            ],
        )
        self.assertEqual(
            steps[-2][-2:], ["--recordings", str(self.validation / "direct-casts")]
        )

    def stream_fixture(self):
        engine = self.root.parent / "engine"
        evidence = self.validation / "direct-casts/casts/evidence"
        cue = self.root.parent / "game.cue"
        for path in (
            cue,
            engine / "build.ninja",
            engine / "compile_commands.json",
            engine / "bin/game.so",
            evidence / "route.txt",
            evidence / "field-seed/card1.mcr",
            evidence / "field-seed/card2.mcr",
            "originals/textures.json",
            "work/t1-extracted/disc/CAST.EMI",
        ):
            self.write(path, {})
        self.casts = [
            {
                "id": num,
                "name": f"Cast {num}",
                "proof": f"ability={num}",
                "loaded": 1000,
                "tick": 1001,
                "archive": "CAST.EMI",
                "archiveSha256": "0" * 64,
                "draws": {},
            }
            for num in sorted(map(int, clips.FINISHED))
        ]
        self.write("work/spell-draws/index.json", {"casts": self.casts})
        return "draw_stream", "--disc", str(cue), "--binary", str(engine / "bin/game")

    def export_streams(self, command, **options):
        if command[3] != "draw_stream":
            return
        folder = Path(command[5])
        folder.mkdir()
        (folder / "audio.wav").touch()

        def timeline(path, ticks, textures):
            frames = [[] for _ in ticks]
            frames[4] = frames[7] = [{"layer": "effect"}]
            return frames, 2

        def audio(wav, path, ticks, total):
            path.write_bytes(b"fLaC" + bytes(60))
            return "0" * 64

        with (
            patch.object(draw_stream, "timeline", timeline),
            patch.object(draw_stream, "audio_track", audio),
        ):
            rows = [
                draw_stream.export_cast(
                    c, self.root, folder, folder, {}, {"vblanks": 1}
                )
                for c in self.casts
            ]
        draw_stream.write(folder / "index.json", {"version": 1, "casts": rows})

    def test_draw_stream_needs_tools_replay_evidence_and_all_measured_ids(self):
        text, calls = self.execute("draw_stream", "--dry-run")
        self.assertIn("-m studio draw_stream", text)
        self.assertEqual(len(calls), 0)
        self.assertFalse(self.root.exists())
        args = self.stream_fixture()
        with (
            patch.object(pipeline.shutil, "which", return_value=None),
            self.assertRaisesRegex(FileNotFoundError, "ninja, flac"),
        ):
            self.execute(*args)
        with patch.object(pipeline.shutil, "which", return_value="tool"):
            self.write("work/spell-draws/index.json", {"casts": self.casts[:-1]})
            with self.assertRaisesRegex(ValueError, "222 direct casts"):
                self.execute(*args)
            self.write("work/spell-draws/index.json", {"casts": self.casts})
            (self.validation / "direct-casts/casts/evidence/route.txt").unlink()
            with self.assertRaisesRegex(FileNotFoundError, "route.txt"):
                self.execute(*args)
        self.assertFalse((self.root / "draw-stream").exists())

    @patch.object(pipeline.shutil, "which", return_value="tool")
    def test_streams_refresh_only_an_installed_catalog_after_validation(self, which):
        args = self.stream_fixture()
        _, calls = self.execute(*args, "--jobs", "2", invoke=self.export_streams)
        self.assertEqual(len(calls), 1)
        step = calls[0].args[0][3:]
        self.assertEqual(
            step[3:],
            [
                "--casts",
                str(self.validation / "direct-casts/casts"),
                "--build",
                str(self.root.parent / "engine"),
                "--jobs",
                "2",
            ],
        )
        self.assertEqual(Path(step[2]).parent.parent, self.root)
        counts = pipeline.status(self.root)["counts"]
        self.assertEqual(counts["draw_streams"], 222)
        self.assertEqual(counts["partial_draw_streams"], 222)

        self.write("app/.rune-studio", "revision")
        _, calls = self.execute(*args, invoke=self.export_streams)
        self.assertEqual(
            calls[-1].args[0][3:], ["app", "--catalog-only", "--root", str(self.root)]
        )

        def corrupt(command, **options):
            self.export_streams(command)
            path = Path(command[5]) / "001.json"
            data = json.loads(path.read_bytes())
            data["phases"]["firstDraw"] += 1
            draw_stream.write(path, data)

        with self.assertRaisesRegex(ValueError, "replay for cast 1"):
            self.execute(*args, invoke=corrupt)
        installed = json.loads((self.root / "draw-stream/001.json").read_bytes())
        self.assertEqual(installed["phases"]["firstDraw"], 4)

    def test_incomplete_stream_index_and_invalid_audio_fail_validation(self):
        self.stream_fixture()
        self.casts = self.casts[:1]
        folder = self.root / "draw-stream"
        self.export_streams(
            ["python", "-m", "studio", "draw_stream", self.root, folder]
        )
        cast = self.casts[0]
        with self.assertRaisesRegex(ValueError, "ordered casts"):
            pipeline.validate_draw_stream(folder, {1: cast, 2: cast})
        (folder / "001.flac").write_bytes(b"missing")
        with self.assertRaisesRegex(ValueError, "audio for cast 1"):
            pipeline.validate_draw_stream(folder, {1: cast})
