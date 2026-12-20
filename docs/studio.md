# HD Studio for Enhanced

Run commands from the pack source directory. Use Python 3.11 or newer. The launcher
and verifier use the standard library. The editor server and image processors need
Pillow. Workflow comparisons need NumPy, PyTorch and ComfyUI. Audio preview uses
FFmpeg. Keep game data in a private folder outside Git.

## Play

Use an Enhanced build with texture-only manifests and Vulkan. Set the executable and
the USA disc with `--binary` and `--disc` when automatic discovery does not apply.
The launcher selects the packs explicitly, verifies their hashes and leaves the
installation unchanged.

```sh
python3 -m studio launch --edition revamp --wide auto
python3 -m studio launch --edition faithful --group lettering --group menus
python3 -m studio launch --edition jade --wide 21_9 --profile radiant --motion standard
python3 -m studio launch --edition revamp --addon battle-chain --addon haptic-feedback
```

| Edition | Treatment |
| --- | --- |
| faithful | ComfyUI bicubic interface, restrained learned detail on eligible world textures |
| revamp | Sharper lettering, gentle smoothing and local contrast on world art, precise geometry and standard motion |
| amber | Revamp with warmer midtones |
| jade | Revamp with greener forest colors |
| dusk | Revamp with violet shadows and midtones |

Choose one edition. The three color variations leave the five interface groups neutral.
Group names describe first capture, so shared assets can occur in another group.
Each edition has 123 numbered texture archives, including one additional desktop
capture pack. All use the same 48,149 unique render keys. 21,660 came from captures
and 26,489 are additional terrain candidates. A match depends on the draw rectangle,
decoded pixels and palette. Unseen keys fall back to Enhanced.

Select one profile. `4x` requests 4× internal and texture resolution. `balanced`
also requests low radiance cascades. `radiant` uses high quality. The four world
palette matches are shared between the lit profiles. Colors can appear on unrelated
objects. Brightmap PNGs are inspection masks. Runtime lighting reads the palette
before filtering. Standard motion smooths compatible geometry. It cannot invent poses.

For manual installation, put selected archives from one edition in Enhanced's
`mods/` directory and enable them in Gameplay → Mods. Use 4× scaling with the All
policy. Keep fewer than 257 archives in one folder. Disable earlier duplicates.
Gameplay scripts are optional. Battle Chain, Tactical Hard, Shared Training and
Seeded Remix can all affect EXP. Second Wind and Field Triage overlap on recovery.
Seeded Remix changes scripted travel. Put the optional language bundle at
`languages/languages.pk4` beside Enhanced, then use Gameplay → Language.

## Inspect and edit

```sh
python3 -m studio serve
```

Open [the local editor](http://127.0.0.1:8787/editor.html). Search for a pack
or key and choose an edition. Paint or import an image, adjust the sliders and
export a PNG or build the owning PK4. Save the original PK4 filename. Loading a new
key discards unsaved work. The server binds to loopback. Stop it with Ctrl+C.
Direct file browsing also works for the slides and comparisons. Browser canvas
restrictions can prevent PNG export from a local file.

```sh
python3 -m studio launch --edition revamp --override "$HOME/Downloads/revamp-title-01.pk4"
```

Overrides must match the selected edition and original archive membership.
The launcher creates a temporary pack directory, mounts it and removes it on exit.
If several textures share a pack, batch the PNGs to keep all changes in one build.

```sh
R="$HOME/bof3-studio"
BASE="$R/editions/revamp/packs"
python3 -m studio import_image "$BASE" KEY input.tiff "$R/edits/my-art"
python3 -m studio textures optimize "$BASE" "$R/edits/my-art" "$R/edits/my-build" --changed-only
```

Use a real render key in place of KEY. The image adapter accepts single-frame PNG,
WebP, TIFF and JPEG. Use the same aspect ratio and a fresh output filename. For
prepared 4× RGB/RGBA PNGs, `textures cook` preserves encoded PNG bytes. `optimize`
re-encodes RGB losslessly. Without `--changed-only` both produce a complete edition
with an updated index suitable for `launch --packs PATH --edition revamp`.
Enhanced restores PS1 coverage and blending. New silhouettes, expanded frames,
different animation timing, direct GLB, PBR and arbitrary shaders require their own
runtime adapters. Converting a render to a matching PNG does not add a new animation.

## Project layout and rebuild order

| Location under the studio root | Purpose |
| --- | --- |
| `work/t1-extracted` | Read-only disc, raw slots, hashes and decoded outputs |
| `work/t2-prepared` | Editable PNGs, Aseprite JSON, GLB, palettes, fonts, messages, audio, video and tables |
| `catalog` | Searchable file and slot index, CSV export and local JSON editor |
| `originals`, `sources.json` | Native render-key PNGs and capture paths on this machine |
| `frames` | Deduplicated 4× sprites with original frame order, timings and offsets |
| `maps`, `materials`, `renders` | Textured maps, rough nonmetallic GLB variants and Blender passes |
| `edits` | User project files and test overrides |
| `editions/NAME/upscaled`, `editions/NAME/packs` | Visual previews and deployable archives with checksums |
| `workflows`, `brightmaps`, `audio`, `scenes` | Experiments, palette matches, playback comparisons and paired captures |
| `addons` | Optional script packs and language bundle |

1. Supply a compatible offline extraction CLI in `REMASTER_CLI`. Run
   `python3 -m studio prepare extract -i DISC.cue` and repeat with `prepare`.
   Use the stage help for tool paths. Keep original input and writable project
   directories separate. Re-index with `python3 -m studio inventory "$R"`.
2. Run `python3 -m studio frames "$R/work/t2-prepared" "$R/frames"`. This reads
   absolute paths in the prepared index. Rebuild that index when moving projects.
3. Build the [base library](faithful.md). Place its packs under `build/base/packs`
   and the matching raw capture pairs under `build/captures`. Build into a fresh root
   with `python3 -m studio build build COMFYUI_DIR "$R"`. Run
   `python3 -m studio textures extract "$R/editions/faithful/packs" "$R/sources.json" "$R/originals"`
   then `python3 -m studio preview "$R"`. Run `python3 -m studio revamp "$R" NAME`
   for each other edition. Output stages expect fresh folders to protect work.
4. To grow an existing project, run a new session with
   `python3 -m studio launch --edition revamp -- --dump-textures NEW_FOLDER`.
   Then run `python3 -m studio extend "$R" NEW_FOLDER GROUP` with an unused
   lowercase group name. The importer validates keys, ignores repeats and
   generates matching bicubic-based archives for all five editions. Retain the
   raw captures and back up your project before extending its indexes.
5. For comparisons use `python3 -m studio workflows "$R" --comfy DIR --models DIR`.
   `--extra DIR` indexes additional workflows. Use `audio`, `materials` and
   `brightmaps` with the same root for optional previews. The Blender stage accepts
   `python3 -m studio prepare render --input MAP.glb --output NEW_FOLDER --directions 2 --auto-fit`.
6. Use `python3 -m studio replay revamp --out NEW_FOLDER` with a local input route.
   The paired-scene generator uses the saved control and treatment reports under
   `build/validation`. Run `python3 -m studio scenes "$R" build` on that corpus,
   then `python3 -m studio gallery "$R" build/base` to refresh links and the app.
   The gallery expects `map-packs.json` and `maps/` alongside the base packs.
   Use `python3 -m studio verify "$R"` before distributing private builds.

## Evidence and limits

The scene browser pairs loaded image sequences and VBlanks. The 960 field pairs
use the base texture treatment and a 2× control. Four shots are black. The 15-shot
playthrough comparisons use 4× internal resolution. The extra desktop pack was added
after the initial comparison run. A separate 21:9 menu check compares the actual
renderer before and after extending the wallpaper. Area 075 failed to display on
the tested warp routes even without replacements. Use the exported model to inspect
that area. Encounter names are area metadata and do not identify individual sprite
banks. Neither frame counts nor changed pixel percentages measure visual quality.

The workflow lab measures covered-pixel color error after downsampling. Inspect
glyphs at reading size and watch repeated animation cycles before promoting a model.
Audio samples are level-matched excerpts. Generic WAV, WebM, JSON and PBR edits
remain authoring assets until a compatible importer is available. The native
game-data editor can rebuild supported disc archives into a separate project.
