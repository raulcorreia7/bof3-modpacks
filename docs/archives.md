# Edit game files and play a changed area

Studio reads an extracted US disc (`SLUS_004.22`). Use your own copy and keep
the source files, rebuilt archives and packs containing retail data private.
Use a trusted network if you serve these files to the browser editor.

## Import once

Run these commands from the tools directory. `TREE` is the folder containing
`BIN` and `SLUS_004.22`. Studio creates an independent copy in `ROOT/disc`
and refuses to discard local changes during a refresh.

```sh
ROOT="$HOME/bof3-tools"
TREE="/path/to/extracted-disc"
python -m studio disc "$ROOT" --tree "$TREE"
python -m studio app --root "$ROOT" --catalog-only
```

Use the last command after the browser editor has been built. A native
session with no project `disc` folder can instead read `BOF3_TREE` directly.
The [source reader](../studio/native/src/archive/disc.rs) ignores unpacked
sidecars. It recognizes the disc executable and configuration, the logo
files, and retail `BIN/*/*.EMI` and `BIN/*/*.STR` files.

## Work with one entry

Open **Game files** and search by path or group. On small screens, step
through **Files → Entries → Preview**. Entry numbers start at zero. In a
browser, append `#sources?file=BIN/WORLD00/AREA024.EMI&entry=13` to the
Studio URL to open an example map layout.

Use the format picker above the preview to switch representations.
**Export** saves that work file. **Replace** applies the edited version to
the current entry. For editable text, **Edit → Apply** validates the draft
in Studio. **Pin A** captures the original, **Pin B** the current version.
Use **Compare** to inspect both. Drafts and undo history stay in memory
when changing files. Export each changed archive before closing Studio.

| Source | Editing path |
| --- | --- |
| Texture or palette | Use indexed PNG for pixels and the matching palette entry for colors. Keep PNG dimensions, bit depth and palette order. A suggested palette needs visual confirmation. VRAM words preserve the stored layout. |
| Party sprites | Open `BIN/PLCHAR/PL012.EMI`, entry 3. Choose **Open sheet** and select an animation. Play, step or scrub the frames. **Show atlas** shows the full layout. **PNG + JSON ZIP** exports the indexed sheet and Aseprite timing. Unpack it and replace either file independently. Keep the 8-bit indices and cell positions. Edit only frame durations in the JSON. |
| Map layout | Edit terrain codes in JSON or change the GLB corner heights in multiples of 16. Keep vertex order, X and Z. **Field** opens the area editor. **3D map** opens the prepared Legacy 1× model, independent of the current draft. |
| Scripts and messages | Use the animation script text, message JSON or PO translation. Choose **Payload** for the decoded entry bytes. Compressed sprites also expose the original stored stream before editing. |
| Music and samples | Use MIDI for a sequence or 16-bit mono 44.1 kHz PCM WAV for a sample. Preserve the sample count. Export the bank as VAB or SoundFont. SoundFont is export-only. |

Extra links appear with the corresponding prepared assets. **Sprites**
opens the selected motion. **Enemies** lists the area’s mapped encounter
art and variants. The US source report leaves one Worker in AREA032
unresolved. **Same stats** opens the matching Worker in AREA002. Its
entire 136-byte record matches but AREA032 has no confirmed local sprite
binding. BENEMY archives contain audio. **Music** opens a prepared cue
only when notes can reach an instrument in the local bank. Silent slots
still support MIDI export.

The **EMI only** label identifies entries that require a rebuilt archive.
**EMI + ZIP** marks candidates for Enhanced validation. Save the original
source separately with **Save original**. The browser streams large
original downloads directly from the project server.

## Play and edit an area animation

In **Field editor**, choose **Actors** for a placed actor or **Scenes** for
the full area list. A placed actor starts on its facing script when the
lookup is available. The clip picker groups slots that share a single
record. An edit changes that record everywhere it is used. Studio shows a
warning when several scenes share the same script section.

1. Open `/app/#field?area=090&scene=2&clip=0`. Scene and clip numbers start
   at zero. Use the previous arrow at the first step to reach step 5 of 5.
2. Select **Compare with original** or click the actor. Drag the wipe over
   the sprite. Use **Same step** to line up both sides. The left side
   keeps the original unflipped pixels. **Flip** changes only the preview
   and exported artwork.
3. While paused, change **Pose 4** to **Pose 0**. This changes exactly one
   byte in entry 4 of `BIN/WORLD02/AREA090.EMI`. Use **Undo** and **Redo**
   to check it. Adjust **Ticks** to hold a pose for longer. Each tick is
   two NTSC fields, about 33.37 ms. The speed control changes only playback.
4. Save **PNG + timing** for an indexed PNG and Aseprite JSON. The JSON
   keeps the pivot, slot and step information, original tick counts for the
   current draft, and the loop position in `meta.bof3` and `meta.frameTags`.
   Use **Enhanced ZIP** to play the edit or **EMI copy** for a rebuilt
   archive. Import the ZIP, legacy PK4, or EMI into the same area to continue editing.

**Pin A** and **Pin B** in the actor and scene panels capture the selected
frame. The original bundle includes its source animation record. The
modern bundle includes the displayed PNG. On a narrow display use **Map**
and **Inspector** to switch between the preview and the editor.

On the US disc, nine clips reach past a loaded palette into terrain data.
Studio clears those entries before drawing the sprite. **VRAM colors**
restores the original adjacent words for comparison. Neither view changes
the archive. Six other clips resolve an out-of-range pose to
a zero-cell list in their own record. Those steps play as empty frames and
stay read-only.

### Retiming a clip

Open `/app/#field?area=061&scene=0&clip=0`. Export **PNG + timing** and
unzip the file. In the JSON, change `frames[0].duration` from `267` to
`834` milliseconds. Pause the same clip and use **Import** to select the
JSON. The first step now holds for 25 ticks instead of eight.

* **Same step** lines up poses. **Same time** runs both clocks from the
  beginning, including the original loop point. Pause or advance one step
  to inspect where the sequences separate.
* For exact delays, edit `meta.bof3.animations[0].ticks` instead of the
  durations. Studio rounds milliseconds to the nearest tick. Use 1-127 or
  256 ticks. If both representations changed, they have to agree.
* `meta.bof3.animations[0].poses` selects existing poses in this clip.
  Leave the source hash, layout, step order, tags and other fields intact.
  Studio rejects stale revisions and files over 256 KiB. An import changes
  the whole clip in one undo step. The PNG is a reference for painting.
  Importing the timing JSON does not change the sprite pixels.

### Check a draft at 1×

With Enhanced and the project disc available, choose **Test 1×** on
desktop. On narrow windows the command is under **File**. Select
**Recorded route** for the standard camera or **At selected cell** to
place the party at the selected map coordinates and capture at tick 2500.
The first check may need to prepare a temporary camp save. The check runs
in the background and leaves your unsaved edits and play profile alone.

Studio opens **Scenes → Field edits** when the draft is still selected.
Otherwise, select it there later. Put either image on either side of the
wipe, inspect the difference image, pin it for Compare, or use the pair as
a Composer backdrop. Repeating the same check reuses its gallery entry.
A different pack or changed frame gets its own entry.

For the browser, export a ZIP and run the matching command from the
mods checkout on the machine with Enhanced. Set `ROOT` to the Studio
project and refresh Scenes after the check.

```sh
python -m studio fields --root "$ROOT" --test-pack AREA061.zip --area 61
python -m studio fields --root "$ROOT" --test-pack AREA090.zip --area 90 --camera 60 13 2500
```

Both runs use 320 × 240 with the vanilla look and no texture replacements.
Only the second mounts your asset pack. The check rejects a missed area,
a mismatched route, a failed mount or an incomplete capture. Add `--json`
to return the saved gallery row to another tool. A zero difference means
the selected camera and tick showed identical pixels. An actor can be
offscreen, idle or already on the next step.

For the two examples above, the longer hold in area 061 changed 814 pixels
at tick 2920. Changing pose 4 to pose 0 in area 090 changed 1,197 pixels
at tick 2500 with the specified camera. These are measurements from
the US disc. Other frames can show a different count.

### Animation format for other tools

Read the unique type 0 entry loaded at `0x800D3800`. All offsets are
little-endian. The first 32-bit section offset gives the directory size
in bytes. Each section starts with a table of 16-bit offsets relative to
the section. Its first offset gives the table size. Repeated offsets alias
one clip. Distinct offsets increase in record order. The last record ends
at the section boundary.

A clip starts with one pose count byte and one step count byte. Each
step stores a delay byte and a pose byte. The pose table follows the last
step. Each 16-bit offset is relative to that table and points to a count
byte followed by five bytes per sprite cell. Preserve the entire pose
table, cell data and trailing padding.

For a changed pair, both delays must be below 128 and both poses must
index this clip. The stored delay 0 means 256 ticks. Preserve all jump
pairs, including self-jumps, and any undeclared pose references.
[Studio validation](../studio/native/src/archive/field_timing.rs) checks
the rebuilt bytes against the original before export. Enhanced repeats
the structural checks against the disc before mounting the pack.

## Choose an output

1. In **Field editor**, select the area. Inspect the terrain, triggers,
   battle grid, actor positions or encounter rows. In **Game files**, use
   the archive and entry number to find the corresponding source.
2. Export a **PNG** to review visible field layers or a **GLB** to edit
   terrain and placements in a 3D tool. Import into the same area.
3. Use **EMI copy** for a complete rebuilt archive. The
   [EMI codec](https://github.com/raulcorreia7/bof3-tools/tree/dfe822c37e5bf35e644136c2997334a902fb3d4c/crates/bof3-emi)
   preserves untouched compressed streams, rebuilds changed LZ77 entries
   and relocates sectors when entry sizes change. A successful rebuild
   proves the container is writable. It cannot establish that a console
   loader has room for resized data.
4. Choose **Enhanced ZIP** for a playable patch. Keep the original open
   when importing an earlier ZIP, legacy PK4, or EMI. Studio includes existing changes
   when you export again. Only changed, supported entries go in the pack.

### Play and combine

On desktop, save these ZIPs under `edits/archives` in the Studio project.
Open **Mix & play → Media → Refresh → Add archive**. Select one or more
packs. **Remove** drops one selection. **Original files** clears the archive
selection. **Save setup** remembers the local filenames. **Export mix**
omits local edits. In the browser, download the ZIP and use a local launcher.

To try an edit with stock graphics, use the media-only mode. Repeat
`--asset-file` for additional archives.

```sh
DISC="/path/to/Breath of Fire III (USA).cue"
python -m studio launch --disc "$DISC" --media-only \
  --asset-file "$ROOT/edits/archives/AREA024.zip"

python -m studio launch --disc "$DISC" --root "$ROOT" --edition revamp \
  --asset-file "$ROOT/edits/archives/AREA024.zip" \
  --asset-file "$ROOT/edits/archives/AREA029.zip" --bank world00_area024
```

The [launcher](../studio/media/launch_media.py) checks for duplicate archive and
entry pairs, then combines distinct edits, banks and scores in one temporary
asset pack. A second edit to the same entry requires a single combined
export from Studio. Renderer controls and `--vanilla` exclude replacements.
For a single pack, Enhanced can also load it directly.

```sh
bof3-enhanced "$DISC" --asset-pack "$ROOT/edits/archives/AREA024.zip"
```

Check the engine log for `mounted N assets`. Older Enhanced builds accept
VRAM and audio only. Field edits require the Enhanced field loader. A
source checksum error means the patch was built against other entry bytes.
Open the matching disc and reapply the edit.

## What Enhanced accepts

Every override keeps the original byte count, load argument and entry
number. Studio and Enhanced validate the supported data before use.

| Entry | Playable changes |
| --- | --- |
| Terrain at `0x80104000` | Signed corner heights, recognized cell codes, valid grid and tile references and existing height-adjustment tables. Keep map dimensions and table sizes. |
| Battle grid at `0x80032000` | Per-cell nibbles within the map. The unused tail stays untouched. |
| Setup at `0x801F2C00` | Actor position in half cells, facing 0-7 and scene IDs in the original script section. Keep the full footprint inside the map. The editor needs the disc executable to locate the setup stream. |
| Exits at `0x801F2C00` | Copy an existing direct destination from the same map, including its position and facing. Exit location, span, orientation, conditions and fallback lists stay fixed. |
| Animation bank at `0x800D3800` | Existing poses and delays of 1-127 or 256 ticks within a clip. Keep section sizes, slot aliases, jumps and frame data. The entry must fit in 64 KiB. |
| Scene table at `0x800E3800` | Existing palette selectors, pages 7/9/11/13, V in steps of eight and modes 1-4. Keep IDs and script sections. |
| Encounters at `0x800E4000` | Slots 0-7 or 255 for empty, plus the appearance rate. Use [Game data](game-data.md) for enemy stats. |
| VRAM, VAB body, SEP | Sector-aligned VRAM pages, paired sample banks and initial tempos of 40-240 BPM in a paired four-slot sequence package. See [Audio](audio.md). |

The field reader addresses entries by load address because table indices
vary across areas. It uses [BOF3 Formats](https://github.com/raulcorreia7/bof3-tools/tree/dfe822c37e5bf35e644136c2997334a902fb3d4c/crates/bof3-formats)
to decode the original records and reconstruct permitted edits. Code, setup
guards and control flow stay fixed.

The US disc contains 1,538 exits. Of those, 1,492 can switch between
existing direct destinations across 162 areas. The 14 conditional exits
have 32 choices including fallbacks and can be inspected. Direct choices
always refer to the original disc, so two exits can exchange destinations
without losing the first target.

### Read an exit record

The [exit reader](../studio/native/src/archive/exits.rs) resolves the
area load record through the disc executable. The program begins with the
little-endian module number `52 + area`. Its aligned setup stream starts at
offset 4 or later and ends before the load record. The load record points
at the exit table at `+0x20`, with the last zero-based row index at
`+0x30`. A usable table starts on a four-byte boundary after the module
number and ends before setup. Eight areas have null pointers and three
refer to setup itself. Studio offers no exit edits for those areas.

Each 12-byte row uses these fields. Multi-byte integers are little-endian.

| Byte offsets | Meaning |
| --- | --- |
| 0-1 | Trigger column and row |
| 2-3 | Destination area, or `FFFF` for a conditional exit |
| 4-5 | Destination X in 8.8 fixed point, or conditional list index |
| 6-7 | Destination Y in 8.8 fixed point for a direct exit |
| 8-9 | Orientation (0 horizontal, 1 vertical) and span in cells |
| 10-11 | Facing with flags, then padding |

The [synthetic test](../studio/native/src/archive/tests.rs) copies the
second direct destination onto the first. Its source trigger stays at
(0, 0), horizontal, one cell wide. Its new destination is area 1 at
(1.5, 2), facing 5. Only offsets 2-7 and 10 can change.

```text
recipient  00 00  00 00  00 01  00 01  00 01  01 00
donor      01 00  01 00  80 01  00 02  01 02  05 00
result     00 00  01 00  80 01  00 02  00 01  05 00
```

For conditional records, load offsets `+0x24` and `+0x28` point to an
array of list pointers and a matching array of one-byte predicate counts.
Each ten-byte choice stores area, X, Y, flag row, flag bit, facing and
padding. One extra choice provides the fallback. These rows are read-only.

## Interchange contract

An Enhanced asset PK4 is a ZIP. `assets/entries.toml` contains one
`[[entries]]` row per replacement with exactly four fields. The archive is
the uppercase disc-relative path. `entry` is zero-based. `sha256` hashes
the original stored payload without sector padding. `file` points to the
replacement bytes. Enhanced checks the original SHA-256 at load time.

Studio includes `assets/catalog.json` for other readers. Version 1 uses the
same row order, lowercase paths and the integer type and load argument from
the original entry table. For a memory-backed entry `address` is the load
address. Other entry types can use it for bank IDs or VRAM coordinates.
The following example uses a synthetic two-by-two terrain grid.

```json
{
  "version": 1,
  "disc": "SLUS_004.22",
  "entries": [
    {
      "archive": "bin/world00/area024.emi",
      "entry": 13,
      "type": 0,
      "address": 2148548608,
      "size": 96,
      "sha256": "cde13d20b5b1c918f7a258d0bb9d79a233021037c1c5f9e3cb5734068591952f",
      "replacement_size": 96,
      "replacement_sha256": "e1247ace3b6d8fe4890c1f5fcd929a0a1f844bee13d0884863e36eae76cc498d",
      "file": "assets/entries/bin/world00/area024.emi/13.bin"
    }
  ]
}
```

Studio rechecks this catalog against the source and replacement on import.
It also accepts earlier manifest-only packs for the selected archive.
Launcher merges include the catalog when every input provides metadata and
the combined catalog fits the 512 KiB metadata limit. A session supports up
to 2,048 distinct replacements, each at most 512 KiB, totaling at most
128 MiB. The source EMI limit is 8 MiB.

## Verify against your disc

```sh
cd studio/native
BOF3_TREE="$TREE" cargo test --locked --lib -- --include-ignored archive:: field::
```

The disc test reads 880 archives and 6,344 entries, including 65 compressed
streams. It verifies byte-identical no-op rebuilds and a checked terrain edit
through PK4 export, import and EMI rebuild in all 200 areas. These checks cover
the US data layout. They do not prove gameplay at every possible trigger.

The [field animation test](../studio/native/src/field/tests.rs) checks
2,694 scene records, 16,045 clips in their scene contexts and 80,034
playback steps. Its reference digest covers bounds, loop positions,
timings and 335,908,055 RGBA pixels rendered from the extracted source.
The [edit test](../studio/native/src/field/motion/tests.rs) checks the
one-byte pose edit, original comparison, long hold, ZIP, PK4, rebuilt
archive and undo.

For a project with an indexed disc, prepared sprites and the music catalog,
run the following from `studio/native` to test the
[Game files editor](../studio/native/src/sources.rs) and sprite playback.

```sh
BOF3_MODPACKS_ROOT="$ROOT" cargo test --locked --lib -- \
  --include-ignored --nocapture sources:: sprites::
```

The [sprite parity test](../studio/native/src/sources/motion_parity.rs)
compares all 273 direct party sheets against the prepared originals. It
checks decoded indices, palettes, 52,376 frame records, timing, tags and
loop metadata. The catalog check joins those sheets with 183 encounter
variants and verifies all 456 prepared sprite folders. These tests read
the local project and generate test edits in memory.
