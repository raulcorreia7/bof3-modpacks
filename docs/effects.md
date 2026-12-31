# Spell colors, draw regions and cast playback

Open **Effects → Spells**, search for `#093` and press **Play** to watch
Inferno from the beginning. In the browser, `/app/#effects?spell=93` opens
the same cast. **Live** opens by default when the project includes its
drawing commands. Use the **Live previews** filter to find those casts.
**Video** opens the recorded battle and is the default for older projects.

## Try an edit in motion

1. In **Live**, choose the edition beside **Legacy 1×**. Both panes use
   the same drawing commands, frame and sound. Legacy draws at 320 × 240.
   The edition draws at 1280 × 960 and uses native art wherever a replacement
   is missing. The count below the timeline shows how many texture bindings
   use 4× artwork.
2. Choose **Edit texture** and select a verified spell texture. For Inferno,
   select `130x192-55d8abc747d883f6`. Change **Light** or paint in **Textures**,
   then return to **Effects**. The open texture's unsaved color and coverage
   changes appear on the right, at the same frame.
3. Switch **Edits** off and on to compare the installed edition with your
   changes. This also previews saved desktop textures and changes to matching
   spell sheets. Studio matches each sheet by upload slot, depth, palette
   slot and CLUT position. Only changed texels replace edition artwork.
4. Toggle **Effects**, **Actors** and **Shapes** to isolate the available
   layers. Shapes include untextured flashes and particles. **Edit texture**
   appears when the cast has a verified spell texture. Some casts use only
   actor movements or procedural drawing.

The renderer replays ordered screen-space triangles and sprites from one
verified run. It interpolates texture coordinates and vertex colors and
applies the recorded PS1 semi-transparency bits and blend modes. Changes
to the artwork affect playback immediately. The route, timing and geometry
come from that run. Live uses a neutral backdrop. **Video** shows the
battlefield and HUD.

The verified USA project contains 222 live streams. They cover 46,830 frames
and 2,124,019 draw commands with zero omitted triangles. Charge, Aura,
Weretiger and the two Depress actions read from pages produced during
the battle. Their live previews use captured texels with the original palette
and transparency. Only stable keys can be exported as replacements. Check
the omission count when opening a trace from another build.

The browser groups small preview images in bounded requests. The first
visible frame can play while the separate game audio mix loads. The sound
joins at the current position if playback is still running. Pause or seek to
cancel a pending start. Changing playback speed also changes the pitch.
Live can play silently without a sound file or audio device.
Switch between **Live** and **Video** to inspect the same frame. The switch
pauses playback and keeps your volume, loop and speed settings.

## Check the emission mask

Use the [companion workflow](artist-workflow.md#3-generate-companion-pbr-maps-and-a-pack)
with `--asset-class effects` for 4× spell art. Check the original blend mode, alpha holes
and the brightest frame. Emission is independent of shadow casting. For native-size
spell masks or exclusions such as status spells, use `tools/generate_brightmaps.py`
with the spell rule names and `--all-categories`. A black mask can be intentional.
Keep interface layers in `ui/` and check that they remain dark in the emission pass.

## Compare a cast

The viewer starts in **Wipe** mode. Drag the divider to compare Legacy 1×
on the left with the chosen edition on the right. Choose
**Side by side** (**Pair** on narrow panels) to see both full frames.
**Before** and **After** show one side while keeping both panes in sync.

- Use **Animate** for a sweep across the visible image. **Bounce** reverses at
  the ends. **Loop** restarts from the left. Click or drag to take control.
  Wipe speed is independent of playback. **Play**, **Loop** and the rate menu below the
  image control the cast. Playback speeds range from 0.25× to 2×.
- Enable **Pan** to drag the picture or zoom with the wheel. Choose **Fit**
  to recenter it or **1:1** to inspect individual pixels.
- Drag the timeline to pause and seek. **−1** and **+1** step one
  frame, or two game ticks. **Key frame** returns to the reviewed still.
  Inferno has 321 frames at about 29.91 fps. Frame 128 is tick 7426.
- The speaker button mutes and restores the previous volume. The slider
  changes playback volume.

## Check the recording

The **Legacy and Revamp** filter lists spells with both recordings.
In **Video**, choose **Legacy 1×** or **Revamp 4×** below the timeline to
play just that recording at the current frame. **Compare** restores both
recordings and plays the Legacy sound.

The browser loads the reviewed still first. Pressing **Play** or seeking
starts video streaming. When both previews are available, the browser starts
with **MP4** and the desktop app starts with **Lossless** WebM. Press the
format button to switch. **Buffering…** means the browser is waiting for
enough data to play both streams together. If playback fails, try one
recording, the other format or **Game capture**. Desktop playback requires
`ffmpeg` and `ffprobe` on the executable search path.

**Movies** uses the same comparison and playback controls. Select treatments
for **A** and **B**, or choose **Preview local edit** for B. Keep the 4∶3
frame and the full 7.70-second duration. The opening always uses the
original soundtrack, even after **Swap**. Drag the waveform to seek.

## Check the color before editing

1. **Game capture** and **Video** show the rendered result, including
   vertex color, motion, game geometry and blending.
2. **Draw** shows the parts of a texture sheet covered by recorded UV
   bounds, at their original coordinates and full palette intensity. Bounds
   can include transparent pixels and areas occluded in battle.
3. **Raw** shows the full sheet with the selected color lookup table (CLUT).
   Each 4-bit bank has 16 colors and each 8-bit bank has 256.
   The raw preview uses half opacity to mark the PS1 blend bit. A zero word
   is transparent. The word `0x8000` is black and can take part in blending.
   Draw previews hide neutral black on additive and subtractive passes.
4. Choose **Raw + draw** to see the raw sheet on the left and the measured
   regions on the right. **Fit draw** crops the preview to the measured
   bounds. **Verified palette** opens a sampled color. **Open palette**
   opens the source bank when no sample is available.
   For example, search for `#120` and choose **Raw + draw**. Whelp Breath's
   **Verified palette · 46** opens a sample from the 4-bit bank at VRAM
   (32, 506) in palette slot 7. The bank at (16, 506) starts at index 16.
   See [palette editing and export](palettes.md) for supported render keys.

A palette without verified render keys supports export only. An unverified
sheet has no confirmed match in the sampled casts. Keep its
raw indices and geometry intact. The survey stores upload-relative rectangles
as `[x, y, width, height]`. Do not pack the masked pieces together for a texture
replacement. The original UV coordinates still apply.

For inventory artwork, open **Effects → Items**. The default compares
the 8 × 8 shared category icon with **Faithful 4×**. Illustrated cutouts and
RGBA sources belong to the separate experimental item pack. Editing its SVG
sheet affects only that pack. Use **Cutout** to inspect the alpha threshold
applied in game, **RGBA** for the editable image, and **8 px** or **32 px**
to check size.

## Prepare live drawing commands

From the mods checkout, use a fresh output directory and your own USA disc.
The generator needs the direct cast evidence, `work/spell-draws/index.json`,
the extracted game data, originals and a Linux Ninja build with
`compile_commands.json`. Install `flac` or pass `--no-audio` for silent
timelines.

```sh
root="$HOME/bof3-tools"
scratch=$(mktemp -d)
python -m studio draw_stream "$root" "$scratch/draw-stream" \
  --casts build/validation/direct-casts/casts --ids 93
```

Omit `--ids 93` to prepare all verified casts. The resulting `draw-stream`
directory belongs beside `originals` and `editions` in the project.
It contains an index, one JSON timeline per cast, optional FLAC files and
native PNGs for uncatalogued textures. Studio reads these files without
decoding a video.

## Record a new pair

Use the ID in `casts/index.json`. Inferno commands 093 and 195 share an
archive and callback. The direct catalog records them separately, with
reviewed stills at ticks 7426 and 7418 respectively. The following example
commands run from the mods checkout and write to a new temporary directory.
The existing validation folder must contain the selected still, cast index
and Dauna battle route. A field or enemy cast also needs the
`field4x/seed/saves` fixture.

```sh
root="$HOME/bof3-tools"
scratch=$(mktemp -d)
mkdir -p "$scratch/casts/images" "$scratch/casts/evidence"
cp build/validation/casts/index.json "$scratch/casts/"
cp build/validation/casts/images/093.png "$scratch/casts/images/"
cp build/validation/casts/evidence/route.txt "$scratch/casts/evidence/"
python -m studio clips --root "$root" --validation "$scratch" \
  --binary ../enhanced/build/linux-x64/bin/bof3-enhanced --jobs 1 --ids 93
python -m unittest studio.tests.test_clips
```

Recording requires FFmpeg with VP9 and Opus support, ffprobe, the matching
game module, and a private USA disc. Add `--disc path/to/game.cue` for an
external disc location. Add `--original-only` to skip Revamp and its packs.
Each successful pair leaves the Legacy files under `clips/` and the Revamp
files under `clips/revamp/`. Each folder contains a WebM, the reviewed PNG
and a JSON verification record. Recording alone leaves the public Studio
index untouched.

The recorder trims stereo 44.1 kHz PCM at integer sample boundaries and
checks the first field's shorter duration. The two replays must agree on
their game events and trimmed PCM before Opus compression. It also checks
the reviewed RGB frame against the decoded VP9 result. Legacy must match
the selected still exactly.

Running the same command again checks the binary, active game module,
disc and referenced tracks, render settings, route, cast pack, saves,
edition packs and Legacy still. Changed inputs, a damaged video, an altered
PNG or invalid verification metadata trigger a fresh recording.

## Reproduce the survey

Run from the mods checkout. Use a private USA extraction with T1 disc files,
T2 tables and the prepared texture manifest. The ordinary export reads the
checked-in survey and needs only Python, NumPy and Pillow. Existing raw images
remain available if the archive SHA-256 differs.

```sh
root="$HOME/bof3-tools"
scratch=$(mktemp -d)
python -m studio spells "$root" \
  "$root/work/t2-prepared/data/tables/abilities.json" "$scratch/spells"
python -m unittest studio.tests.test_spells
```

For a new measurement, use a matching Linux x86-64 Enhanced CMake/Ninja
debug build with `compile_commands.json`, `bin/game.so` and
`bin/bof3-enhanced`. Use a build you trust because the diagnostic reuses its
compiler and linker commands. The validation directory needs the local
`spells/index.json`, `casts/index.json`, `casts/images`, battle route in
`casts/evidence/route.txt` and `field4x/seed/saves` made by Studio. Provide
`--disc path/to/game.cue` when the USA cue is outside the decomp input tree.

```sh
build=../enhanced/build/linux-x64
python -m studio spell_survey "$root" "$scratch/observed.json" \
  --build "$build" --validation build/validation --jobs 2
python - "$scratch/observed.json" <<'PY'
import json, sys
from pathlib import Path
observed = json.loads(Path(sys.argv[1]).read_text())
expected = json.loads(Path("studio/spell_regions.json").read_text())
changed = sorted(k for k in observed.keys() | expected.keys() if observed.get(k) != expected.get(k))
if changed:
    raise SystemExit(f"Review differing archives {changed}")
print(f"Verified {len(observed)} archives")
PY
```

Use a new output file for every run. Add `--ids 93 120` to survey only those
primary casts. Compare just those records when running a subset. The probe
relinks one GPU object in temporary storage and uses isolated saves and packs.
It checks each selected still against its original PNG before accepting a
record. The installed renderer and ordinary builds contain no trace code.

## Evidence and limits

The US battle selection tables determine the archive for each action. The
survey follows `EMI_LoadToVRAM` in the decomp at `src/engine/emi/loader/emi.c`
and `src/engine/gfx/palette/gfx_palette_upload.c`. It reassembles each 2048-byte
sector as 32 × 32 words, applies overlapping uploads in order, and checks
owned VRAM words before using a palette. RGB15 entries must match the archive
exactly. Only observed transparency-bit changes on used black entries are
carried into draw previews.

The probe stops at a texture-page change or the next spell. The `through`
value records the exclusive end of the observation window. Chill needs
32 extra VBlanks to observe the last seven rows of its second sheet. The draw
count records textured submissions with a matching depth and palette.
Several submissions can cover the same pixel.

The tested USA data contains 144 battle archives and 228 ability rows.
Of 143 verified casts, 76 have their own texture uploads. The probe reproduced
all 76 selected PNGs byte for byte. It confirmed 85 palette views across 83
of the 97 uploads in 70 archives, covering 192,947 draw submissions. Five
views used black entries whose transparency changed during the cast.
The export preserves the original 118 raw PNGs and adds 65 shared preview
PNGs. Six texture-bearing casts had no confirmed draw on their own pages.
Their IDs are 006, 008, 013, 039, 121 and 123.

A separate comparison of the old and corrected UV logic found eight affected
effects. The old renderer could wrap long atlas strips across the page boundary.
Inferno's vertical UVs from 64 to 255 then sampled the green top of the sheet.
The corrected renderer preserves that strip while allowing mirrored sprite
cells to wrap. These figures compare the same 320 × 240 frame and count pixels
with a change of at least 8 in any RGB channel. They measure the effect of
the fix independently of texture upscaling. The two control shots, Thunder
Strike (004) and Whelp Breath (120), were byte-identical across the two runs.

| Ability | Game tick | Pixels changed |
| --- | ---: | ---: |
| 066 Tsunami | 7290 | 85.25% |
| 093 Inferno | 7426 | 42.25% |
| 096 Blizzard | 7348 | 9.06% |
| 114 Fire Whip | 7532 | 46.25% |
| 126 Shadow Breath | 7530 | 12.70% |
| 131 Kaiser Breath | 7570 | 35.74% |
| 132 Doom Breath | 7402 | 89.97% |
| 223 Tempest | 7386 | 12.55% |

## Replay a specific USA action

The default `python -m studio casts` run keeps the 143 representative casts used for
the draw survey. Add `--direct` to validate each assigned ability separately.
With the USA spell catalog, routes and disposable camp cards prepared, run
these commands from `mods` using an Enhanced build that exposes `action_type`
and `action_id` in `game.battle.state()`.

```sh
exe=../enhanced/build/linux-x64/bin/bof3-enhanced
python -m studio casts --direct --binary "$exe" --jobs 2
python -m studio clips --validation build/validation/direct-casts \
  --binary "$exe" --ids 36 37 140 --jobs 2
```

The direct index at `build/validation/direct-casts/casts/index.json` records
222 verified actions from 223 IDs with an assigned archive. Each `id` names
the command used. `sharedIds` lists commands with the same declared archive
and callback. For example, Slow, Blunt and Weaken share a callback but draw
different colors. The `proof` field records the acting slot and either the
target selector before the effect or an individual target at hit resolution.
The archive trace must also match the expected battle scene and effect.

In 219 replays the original command and resulting ability matched. Three
commands roll a second ability before loading artwork. The trace records both
IDs. On the tested route Recall (36) rolled Frost (94), while MagicShuffle
(37) and Trump (140) rolled Quake (102). Trump required zero AP. For these
rows `declaredArchive` belongs to the command, and `archive`, `resolvedId`,
`resolvedName` and `resolvedSelection` describe the actual effect.

ID 80 remains in `missing` because its USA menu allows field use only.
The `unsupported` list explains five commands with no BMAGIC archive and
seven archives outside the ability table. These include the three Kaiser
dragon images and the Hourglass item effect. No separate spell recording
is inferred from those files.

### Measure the final effect frame

Run from `mods` with the trusted Linux build described above, the direct
cast index and its private evidence. The timing command relinks a temporary
observer against the build's own battle record definitions. It reads the
running `game.so` without changing the engine or writing battle fields.
Use a fresh output file and the same USA disc as the cast capture.

```sh
python -m studio spell_timing "$HOME/bof3-tools" "$scratch/timing.json" \
  --build ../enhanced/build/linux-x64 --validation build/validation/direct-casts \
  --catalog build/validation/spells/index.json --jobs 2
python -m unittest studio.tests.test_spell_timing
```

Use `--ids 38 64 67 93` for a short run. Each replay must match its original
poster bytes, ability event, scene, archive load and selection callback.
The observer samples battle state at the first GPU submission of each
rendered VBlank. `loaded` is absolute. Other times are offsets from it.

- `callback` and `magic` are the final observed selection and child magic
  slots. `draw` records the last verified submission from the spell's own
  texture pages. Shared art, color effects and procedural graphics can be
  visible with no such draw.
- `lastEffect` is the final sample inside effect playback. `finished` is the
  first sample outside it. A null value means no exit was observed before
  `observedThrough`. Investigate or increase `--duration` before using it.
- `leaveTurn` and `nextAction` distinguish the turn transition and next
  command from `nextMagic`, the next archive load. Physical attacks can
  start without loading another spell.

All 222 direct replays reached the end of effect playback. In 37 cases
that transition happened more than 480 VBlanks after load. The final
dedicated texture draws for IDs 38, 67, 113, 114 and 132 were at offsets
894, 534, 552, 534 and 504 respectively. In all 222 runs the turn changed
28 VBlanks after the effect finished.

Direct captures of Sanctuary, Identify, Pilfer, Foretell and Steal send
one Cross press after the standard input route to close the result panel.
The earlier posters match byte for byte. Weretiger uses a temporary copy
of the generated camp card with Rei in Yraall and party archive PLP457.
Rei occupies sprite section 0 there. The early PLP034 lineup puts Rei in
section 2, where the transformation waits on a zero-length sprite script.
The verified direct run loads MAGIC064 at 3860, shows the transformed Rei
at 4400 and exits effect playback at 4570. The source card stays intact.
