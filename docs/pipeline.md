# Rebuild a Studio project

Run these commands from the mods directory. Keep the project, build directory,
disc data, model files and recordings private. Run one stage at a time.
Use `--dry-run` to print commands and report missing inputs for that stage.
The plan reflects files already present. For example, run `catalog` first
to include the sprite previews in the `textures` plan.

## Set up the inputs

Use Python 3.11 or newer with NumPy and Pillow. Audio mastering also needs
SciPy and SoundFile. The captures require headless Vulkan, the SVG artwork
uses `rsvg-convert` and the recordings use FFmpeg and ffprobe.

Create a managed project from a USA disc image or an extracted disc folder.
For an image, the import uses the compatible `bof3` executable. To import
later, omit `--disc` when creating the project and run
`python3 -m studio project import "$BOF3_MODPACKS_ROOT" --disc "$DISC"` once.

```sh
export BOF3_MODPACKS_ROOT="$HOME/bof3-tools-new"
python3 -m studio project create "$BOF3_MODPACKS_ROOT" --disc "$DISC"
python3 -m studio pipeline status --json
python3 -m studio pipeline extract --dry-run
```

An explicit command option takes precedence. Captures use the imported source
before any machine default. The other paths can be set for the whole session.

| Pipeline option | Environment | Use |
| --- | --- | --- |
| `--root` | `BOF3_MODPACKS_ROOT` | Select a Studio project. |
| `--disc` | `BOF3_DISC` or `BOF3_TREE` | Select a local image or extracted game folder for a run. |
| `--enhanced-root` | `BOF3_ENHANCED_ROOT` | Locate the Enhanced checkout with its replay routes. |
| `--binary` | `BOF3_BINARY` | Select the Enhanced executable. |
| `--extractor` | `REMASTER_CLI` | Select the offline `remaster` executable. |
| `--tool` | `BOF3_TOOL` | Select the `bof3` executable for extraction, dialogue and instrument banks. Catalog skips dialogue if unavailable. |
| `--ffi` | | Select the shared library for extraction. |
| `--comfy` | `COMFYUI` | Select a local ComfyUI checkout. |
| `--models` | `UPSCALE_MODELS` | Select the upscaler model directory. |
| `--comfy-python` | `COMFY_PYTHON` | Run the render commands with Python and ComfyUI's dependencies. |

The [desktop and browser editor](studio.md) share one Rust application.
Use `python3 -m studio app --root "$BOF3_MODPACKS_ROOT"` to install the browser
build. You can run the pipeline before installing either client. For a later
index change outside the pipeline, run `python3 -m studio app --catalog-only
--root "$BOF3_MODPACKS_ROOT"` or start the server with `--watch`.

Neural editions need the selected
[local models](model-selection.md). All 20 editions together use eight model
files. Rework uses Anime and UltraLite. The [model loader](../studio/processing/networks.py)
checks ComfyUI's `models/upscale_models` and the local tools directory.
The pipeline looks for `.venv/bin/python` in the ComfyUI checkout and then in
its parent. Plain CPU editions can run with just the regular Studio Python.

For managed projects, `BUILD` below means `ROOT/.studio/build`. The project
keeps generated routes there. An external `--build PATH` must be empty or
already marked with this project's ID. Reuse the same path on each run.
Libraries without `studio.json` retain the sibling `ROOT-build` default.

## Build and check the full project

```sh
python3 -m studio pipeline extract
python3 -m studio pipeline catalog
python3 -m studio pipeline textures
python3 -m studio pipeline actors
python3 -m studio pipeline artwork
# Inspect the generated artwork in the private validation directory.
python3 -m studio pipeline apply
python3 -m studio pipeline audio
python3 -m studio pipeline listening
python3 -m studio pipeline movies --anime
python3 -m studio pipeline workflows
python3 -m studio pipeline spells
python3 -m studio pipeline draw_stream
python3 -m studio pipeline compare
python3 -m studio pipeline refresh
python3 -m studio pipeline verify --complete
```

| Stage | Result |
| --- | --- |
| `extract` | Extracted T1 data and prepared T2 assets under `work`. Skip when these already exist. |
| `catalog` | Checked disc files, animation sheets and indexes for the asset library, game data, dialogue, audio, music, spells and items. Run `pipeline disc` to verify an imported disc or index an extracted workspace. |
| `textures` | Faithful originals, independent render sources, 200 maps, selected texture editions and sprite previews. |
| `actors` | Hero, transformation and enemy draws across installed editions. |
| `artwork` and `apply` | Editable PNGs followed by a separate installation into the intended editions. |
| `audio` | Master tracks, XA packs and instrument banks. |
| `listening` | [Level-matched listening trials](audio-research.md) on 12 passages. For local models add `--audio-models DIR` and optionally `--audio-vae FILE`. |
| `movies` | Opening movie packs. Use `--anime` for the additional learned treatment. |
| `workflows` | Eight test crops across 11 methods, their measurements and ComfyUI graphs. |
| `spells` | Direct cast evidence, missing spell draws, the Revamp Inferno correction and paired recordings. The first run creates a camp card if needed. |
| `draw_stream` | Editable actor, effect and primitive layers for all 222 direct casts, with synchronized FLAC audio. Refreshes an installed Rune catalog. |
| `compare` | Matched field, story, widescreen and display comparisons using installed editions. |
| `refresh` | Scene metadata, palette links, light masks, [PBR and Relief previews](models.md), duplicate groups, asset bindings and the gallery. An existing Rune browser installation also receives a catalog refresh. |
| `verify` | Decoded archive pixels, alpha, previews and animation timings. `--complete` additionally requires all 20 editions, the expected display profiles, exact preview counts and complete 4×, material and relief map sets. It compares mesh geometry, UVs and embedded images with their sources. |

Use `--jobs 1` through `--jobs 6` to limit supported parallel steps. For a smaller
project, start with `textures --edition revamp`, choose artwork groups below
and run `verify` without `--complete`. Faithful provides the base for every
derived edition. Repeat `--edition` to select more than one. With all inputs
available, a fresh full texture run makes Faithful, applies the supplement,
renders 19 derived editions, generates 19 sprite previews per sheet and
deduplicates those previews. Bicubic uses the prepared frame previews.

The full USA reference run produced 239 PK4 archives per edition. Of these,
236 contain textures. The three remaining archives are 4×, Balanced and
Radiant presets. The `texture_packs` count in `pipeline status --json`
includes only archives that contain keys. A pack that overrides a shared
key affects every draw with that key.

To test a relocated project, close the editor, move the managed project
folder and run `python3 -m studio project verify "$ROOT"` at the new location.
The project ID travels with the directory. The source check covers the
imported disc files. Run `pipeline verify --complete` to check derived art.

## Validate editable battle layers

Run `pipeline draw_stream --dry-run` after `spells` to check the local inputs.
Keep the same project and private build directory. This stage uses
`work/spell-draws/index.json`, the extracted battle archives and the route
and field cards in `BUILD/validation/direct-casts/casts/evidence`. It also
needs `flac`, Ninja and the Linux Enhanced build tree containing
`compile_commands.json`, `build.ninja`, the compiled objects and `bin/game.so`.
Point `--binary` at that tree's `bin/bof3-enhanced`. The stage relinks a
temporary observer with the build's C++ compiler. The pipeline's `--build`
continues to select the private Studio build directory.

Each replay checks the action proof, archive digest and recorded render keys.
The pipeline checks the staged timeline, poster, effect boundaries, omitted
triangle counts and FLAC file for every cast before replacing `draw-stream`.
Use `pipeline status --json` to see `draw_streams` and `partial_draw_streams`.
The verified USA run produced 222 streams with 46,830 frames and 2,124,019
draws. No triangles were omitted. Charge, Aura, Weretiger and both Depress
casts reuse pixels the game draws during playback. The observer samples
those pixels from the rendered texture page and packs them into a local
atlas. Those samples have no stable Enhanced replacement key. Use
[Effects](effects.md) to compare the live layers with the full battle.

## Captures and optional field packs

For a new disc build, `textures` creates the base then applies the supplemental
captures before rendering other editions. On the USA reference data this
adds 1,176 draws to 48,040, reassigns 63 existing draws to the lighting, icons
and portraits groups and restores release pack boundaries. Actor and spell
extensions add 82,247 and 3,998 draws respectively, for 135,461 unique keys.
For a portable build leave the initial Faithful pass on CPU. To add
model detail, choose **Faithful · Anime 6B detail** in the stage controls
or run the following in a fresh extracted project.

```sh
python3 -m studio pipeline textures --edition faithful --faithful-model --dry-run
python3 -m studio pipeline textures --edition faithful --faithful-model
```

The optional pass requires the ComfyUI interpreter and
`RealESRGAN_x4plus_anime_6B.safetensors`. It batches equal-sized pages, keeps
the interface on the portable recipe and applies learned detail on world
tiles at least 16 pixels wide and high. The World recipe mixes 70% bicubic
with 30% nearest, clamps the learned residual to ±10% of channel range and
adds one quarter of that residual. Coverage remains a separate input.

The switch affects the initial base only. It cannot be combined with
`--source` or applied over a previously cooked base. To compare recipes,
keep them in separate projects. Install other editions by repeating
`textures` without the switch. Model batching and driver differences can
change the rounded output. Compare the decoded image and coverage, then
use archive hashes to check a particular release. On one USA rebuild the
49,216 source keys and their pack membership matched the reference after
the supplement. Mean absolute RGB difference was 0.0039 on a 0-255 scale
and the largest channel difference was 2.

To start from an [existing release](seed.md), use
`textures --source "$RELEASE"` once in a fresh workspace. This bypasses the
base and supplement capture steps. Only legacy libraries automatically use
`base/packs` in the chosen build directory.

Run `pipeline supplement` to finish an unextended Faithful base separately.
It reuses the nine captured groups in `BUILD/validation/supplement` when
available. The optional 154 neighboring field draws stay in
`BUILD/validation/supplement-extra`. Build them as an independent project with
`python3 -m studio pipeline extra`. Its default editions are Faithful and
Revamp. Repeat `--edition` to choose others. Open `BUILD/extra` separately or
mount its matching `EDITION-fieldextras-01.pk4` alongside the primary packs.

## Rebuild selected artwork

```sh
python3 -m studio pipeline artwork --asset lettering --asset icons
python3 -m studio pipeline apply --asset lettering --asset icons
```

| Asset | Editable folders under `BUILD/validation` | Installation |
| --- | --- | --- |
| `lettering` | `font-finish`, `typeface` | Revamp uses Font Fidelity. Rework uses Typeface. |
| `icons` | `icon-fidelity`, `icon-repaint` | Revamp uses Refine and Rework uses Repaint. The refined item pack is also published. |
| `portraits` | `portraits` | Rework receives the finished menu and shop portraits. The study renders the 22 required Anime and UltraLite inputs from the selected source keys. It can run without full neural editions. |
| `lighting` | `lamps`, `emitters` | All installed editions receive the reviewed native masks. |
| `spells` | `spell-finish` | Revamp receives the Inferno correction after the original spell draw is available. |

By default the two artwork stages include spells when the spell packs are
installed. Three party-panel digits share lettering keys. The icon pass owns
those digits, including after a lettering-only update. Applying icons keeps
existing cast recordings. Rerunning `spells` reuses captured draw evidence,
skips the extension when already installed and checks the evidence against
the originals before publishing the cast index.

## Reruns and edits

The pipeline generates related folders together in temporary storage and
records their content hashes in a sibling `.studio-generated.json`. A failed
generator leaves the previous group available. Edited or unrecognized output
blocks replacement. Keep those files for `apply`, move them aside, or choose
a fresh build directory. Refresh leaves untracked palette, brightmap, PBR
and Relief folders alone. It uses the new PBR files for Relief before
publishing either set.

Scene preview groups have private `.frames-*.json` receipts alongside their
PNGs. Each receipt records input and output hashes and the control used to
measure differences. An unchanged pair reuses its measurement, including
after moving a project. A changed control invalidates every dependent
measurement. A missing preview can be regenerated. Move hand edits out of
the generated group to unblock a refresh. Replay checks still run.

Use `status --json` for current counts and missing indexes. Use `verify` for
pixel and timing checks. Run `python3 -m studio app --root "$BOF3_MODPACKS_ROOT"`
once to build the Rune browser editor. Subsequent refreshes run
`app --catalog-only` for that installation.
