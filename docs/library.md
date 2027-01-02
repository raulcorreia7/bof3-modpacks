# Inspect the asset library

Open **Library** in Studio on desktop or use `/app/#library` on the Studio server. Search by filename, archive, slot, format or area number. The desktop app uses the private inventory. The browser library receives a filtered CSV of approved prepared assets. Keep the project off generic static file servers.

On small screens, tap a row to inspect it. **List** returns to the results and **Filters** opens the stage, group and format controls that apply to this project. A narrow actions row can scroll sideways.

## Start with the files you have

- For a disc-only project, open **Game files** to search the indexed disc. Library links to it when the index is available. You can also import your own files in **Projects**.
- A prepared project needs `catalog/inventory.csv` for Library. Rune reads the CSV directly. No generated JavaScript catalog, preview blocks or demo files are required. Older inventories can omit companion metadata. Search still uses the paths and file types that are present.
- After indexing on desktop, choose **Reload inventory**. For the browser, refresh Studio's project manifest and reload the page after adding files.
- **Showcase** at `/app/#demo` lists chapters with both images available. The tour skips incomplete comparisons. **Guide** displays notes and links on small screens. Recorded Inferno playback requires both clips and the cast clock. Music comparisons require both excerpts. Missing recordings leave the still comparison available.

Maintainers can change chapter names, comparison pairs and optional resources in `studio/showcase.json`. Its chapter IDs match the navigation links and guide text in `studio/native/src/showcase/tour.rs`. Paths are relative to the project. Rebuild Rune and the web manifest after changing this file. The manifest lists existing bundled paths and skips symbolic links.

## Follow an asset to its source

Use `/app/#library?path=work/t2-prepared/data/tables/weapons.json` to open
one exact prepared file. Duplicate reports use the same path lookup. Editing
the search text returns to normal keyword search.

Choose **Game files** on a linked entry to open its source archive and, when
known, the original slot. Use **Edit table** on equipment, shops, abilities
or level growth. **Enemy data** scopes encounters to their area. **Dialogue**
opens the corresponding message bank. **Field editor** opens the area for
a prepared mesh. **Music** follows a prepared sequence to the cue that owns
its MIDI file, including scores shared by several slots. The speaker and
volume slider set the listening level before or during a Library preview.
They leave exports unchanged.

- Search for `world00_area024` and choose its GLB. The catalog draws the walkmesh from the matching layout. Choose **Inspect 3D** to open Maps. Choose the companion `.area.json` or the desktop area-cells record to see the battle layer.
- Grid colors distinguish numeric codes. Dark cells hold zero. Color alone does not establish passability. The grid excludes reserved entries at the end of the battle table.
- Choose a GPL palette to inspect ordered colors. On desktop, select a raw CLUT for its companion image and source header. For BIN, EMI0 and EMI8 records, check for matching decoded text or JSON alongside the header. A hex preview alone does not imply editing support.
- Look for matching atlases for bitmap fonts, WAV renders or bank samples for sequences and instruments. The browser uses the WebM opening preview when present. The original MKV is available separately.

Scroll inside a long JSON document to keep the controls in view. Click the
text to edit, use **Ctrl+Z** to undo and **Download JSON** to keep a local
copy. **Validate** checks JSON syntax. Desktop **Save revision** keeps JSON separately under `edits/library`. Browser drafts and revisions last for the session. Download a copy before closing. Saving a revision leaves installed packs unchanged.

## Start with a new project

From `mods`, set `ROOT` to a new private project directory and `BOF3_DISC` to your USA disc cue. Extraction and preparation require a compatible offline CLI. Set `REMASTER_CLI` to its executable path or pass `--tool` before the stage for a one-time override. With neither override, Studio looks for the `remaster` command on PATH, then in the active Python installation's scripts directory. Existing prepared files can be indexed directly.

```sh
python -m studio prepare --root "$ROOT" extract -i "$BOF3_DISC"
python -m studio prepare --root "$ROOT" prepare -i "$BOF3_DISC"
```

The driver passes `--offline -w "$ROOT/work" -o "$ROOT/out"` to each stage. The catalog expects `work/t1-extracted` and `work/t2-prepared`. Check the external CLI's options with `python -m studio prepare extract --help` or `python -m studio prepare prepare --help`. Use `--dry-run` when supported to check input and output locations before a full extraction.

## Rebuild optional offline previews

Run from `mods` with FFmpeg on PATH. Set `ROOT` to an extracted Studio project. To regenerate previews from an existing `catalog/inventory.csv` in a separate private folder, use a fresh output directory.

```sh
python -m studio previews "$ROOT" --output build/validation/library-preview
```

Omit `--output` to generate the project's private header blocks. Each JSON
block corresponds to 256 ordered inventory rows. The header limit is
256 bytes for ordinary binaries, 3 KiB for text, 16 KiB for palettes and
256 KiB for each map JSON input before compression. Keep them private.

For the Rune editor use `python3 -m studio inventory "$ROOT"`. This updates
the CSV and movie proxy without generating the optional header blocks.
The browser requests the filtered inventory and reads the selected file on
demand. If you also use offline header exports, rebuild them after the CSV.

## Cook an edited opening

Use a fresh output directory and a square-pixel 4∶3 edit with 231 frames at 30 fps or 462 at 60 fps. Cooking requires FFmpeg and ffprobe. Verification also needs Studio's image dependencies, an Enhanced binary with ZIP pack support and the original disc.

```sh
python -m studio movies "$NEW" --edit "$EDIT"
python -m studio movies "$NEW" --verify "$ENHANCED" --disc "$BOF3_DISC"
```

The private `opening.zip` contains 720p, 1080p and 1440p MPEG-1 picture streams. Each plays at 60 fps with XA audio from the game. To generate restored variants from an extracted master, use `python -m studio movies "$NEW" --root "$ROOT"` in place of the first command. This requires NumPy and `work/t2-prepared/fmv/capcom30.mkv`. The catalog WebM preview is generated separately by the previews stage.

## Verify

```sh
python -m unittest studio.tests.test_previews studio.tests.test_prepare studio.tests.test_movies
(cd studio/native && BOF3_STUDIO="$ROOT" cargo test --locked --offline library:: -- --include-ignored)
```

Use an absolute project path for the native tests. The ignored coverage check requires a complete private extraction and local Cargo dependencies.
