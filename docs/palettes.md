# Editing PS1 palettes in HD Studio

Open **Palettes** on desktop or in Rune at
`/app/#palettes?id=etc_first_slot8&index=199&depth=4`. Use **Ctrl+K** to find
an archive or slot. The URL points to a source, absolute index and bank depth.
An optional `sample` selects a preview by its zero-based position.

**Sprites → Palette** opens a verified sheet or actor sample in the same editor.
The example pose may differ from the current frame. The gray index image stores
slot numbers. To inspect actual color, compare the original CLUT against
the working palette. Save JSON or CLUT for a lossless trip through other tools.

1. Search for a source such as `ETC/FIRST` or `WORLD00/AREA001`. Enable **Mapped**
   to restrict results to sources with verified render keys.
2. Pick a swatch or a pixel in a sample. The 4-bit view selects 16 colors per
   bank and the 8-bit view selects 256 where available. Switching views keeps
   the source order. Two equal colors can have different uses.
3. Edit a color, compare the original and working images, and undo or reset as
   needed. A sample is an indexed preview. The final game image also includes
   the chosen edition's artwork, coverage and lighting.
4. Save JSON or CLUT before leaving the editor. Compare the last export to the
   working image. Reopen the same source identity to import edits.
5. For mapped RGB edits, choose the installed edition and build a ZIP. Desktop
   uses the local Python cooker. The browser sends the draft to
   `POST /palettes/cook` on the Studio server. Local file previews can still
   export palette files without a server.

## Interchange

Each source word has red in bits 0-4, green in 5-9, blue in 10-14 and STP in
bit 15. Zero is transparent. `0x8000` is visible black with STP set. The blend
effect also depends on the drawing command. An RGB value of black alone cannot
express both states.

| File | How to use it |
| --- | --- |
| JSON | Lossless, source-bound master. Keep `format`, `id`, source `sha256` and the length of `words` intact. |
| CLUT | Lossless unsigned little-endian 16-bit words, with no header. Select the matching source before import. |
| PNG | RGBA swatch grid, 16 pixels wide, row-major. Each pixel is one slot. Keep dimensions and ordering. Alpha zero means transparent. |
| GPL | GIMP/Krita palette with slot labels. Import follows file order, regardless of labels. |
| PAL | JASC-PAL 0100 RGB text. Some editors cap palettes at 256 colors. Check the count before saving. |

PNG, GPL and PAL imports quantize RGB to five bits and use the original slot
to restore flags where possible. RGB-only files cannot carry custom STP or
transparency. Keep duplicates and avoid sorting, palette optimization, scaling,
color correction and dithering. All 893 unedited sources round-tripped exactly
through all five Studio codecs with the matching original metadata. External
editor behavior can vary.

## Build and preview without installing

Run from `mods` with Python, Pillow and NumPy. The source root needs T1 raw
assets and disc executable, T2 prepared metadata and meshes, the original
Enhanced texture catalog and installed editions. Generate into a fresh output.
For a separate test root, link the input directories read-only by convention.
The commands below write only to a new scratch directory.

```sh
root="$HOME/bof3-tools"
testroot=$(mktemp -d)
for name in originals editions work frames characters.json enemy-sources.json sources.json; do
  ln -s "$root/$name" "$testroot/$name"
done
python -m studio palettes export "$testroot" "$testroot/palettes"
id=etc_first_slot8
python -m studio palettes convert "$testroot" "$id" \
  "$testroot/palettes/files/$id.png" "$testroot/source.json"
python - "$testroot" <<'PY'
import json, sys
from pathlib import Path
folder = Path(sys.argv[1])
doc = json.loads((folder / "source.json").read_text())
assert doc["words"][199] == 0xad6b
doc["words"][199] = 0x901e
(folder / "edit.json").write_text(json.dumps(doc))
PY
python -m studio palettes cook "$testroot" "$id" "$testroot/edit.json" \
  "$testroot/shop.zip" --edition faithful
python -m zipfile -e "$testroot/shop.zip" "$testroot/shop"
python -m studio launch --edition faithful \
  --override "$testroot/shop/packs/faithful-icons-01.zip"
```

The ZIP includes full replacement archives for the affected owners, a catalog,
a receipt listing keys and indices, CLUT and JSON drafts, and a launch command.
Pass each extracted pack ZIP with its own `--override`. Keep the same base edition
and omit the overrides to return to its original look. Two ZIPs that replace
the same pack ZIP cannot be stacked. A change to a shared render key follows that
key across scenes.

The JSON request for the browser cooker has exactly `id`, `sha256`, `words` and
`edition`. The digest identifies the original source. The cooker rechecks the
index map against the original STP-bearing source SHA-256, native dimensions
and Enhanced FNV key. It adds each edited slot's signed RGB difference to its
corresponding 4×4 blocks in the edition, clamps channels, then verifies each
rebuilt archive. Strong changes can clip highlights. The renderer retains the
original coverage and STP. Changing either blocks the entire ZIP request.
Unmapped RGB slots remain in the saved draft and cannot change gameplay.
A draft without any mapped changes cannot produce a ZIP.

## Spell colors and recorded battle draws

Open Inferno at
`/app/#palettes?id=bmagic_magic093_slot5&index=1&depth=8&sample=0`.
Texture slot 4 supplies the pixels. Palette slot 5 supplies the color table.
The example uses the 8-bit bank at CLUT (0, 506). The menu lists a sample for
each verified action, texture upload and bank. A sample is a native indexed
rectangle. Use the battle recording to see the animated geometry, tint and
additive blending. Two spells using one archive can have different colors.
For example, Slow, Blunt and Weaken have purple, pink and green effects.

For an existing project, import the native spell render keys into the texture
catalog and cook their base packs before exporting palette mappings. Point
the exporter at the matching [draw survey](../studio/rendering/spell_draws.py).

```sh
python -m studio palettes export "$root" "$testroot/with-spells" \
  --spell-draws build/validation/direct-casts/draws
```

The optional argument names a directory containing `index.json` and the
captured `spells/<render-key>.bin` files. For a relocatable project, keep
the survey index at `work/spell-draws/index.json` under the project root.
The exporter discovers it there and uses `sources.json` to locate existing
native pairs if the survey directory has no copy. Keep the whole palette
output together. Both editions of Studio use `spells.json` for the links
keyed by replayed ability ID. Each link
gives the palette ID, texture slot, bank depth, CLUT coordinates, page,
example UV, sample number and first visible color index. Without survey
evidence the raw palette still exports.

[The mapping pass](../studio/project/spell_palettes.py) verifies the archive
digest and replays its 32×32-word uploads in sequence. Later writes own
overlapping VRAM words. It unpacks the requested 4- or 8-bit page, applies
the CLUT offset and checks every RGB channel of the captured rectangle.
The reported UV is one matching origin. Repeating patterns are accepted
only if every possible owned placement agrees on both the texture slot and
the entire index map. A different palette index with the same RGB value
can change which pixels an edit touches.

For each accepted draw the exporter reconstructs the captured STP bit
per used index, then verifies its native bytes against both SHA-256 and
the Enhanced render key. The cooker repeats these checks. If battle code
turns a transparent word into STP black or back, the editor cannot show
that coverage change. Those draws, conflicting index maps and draws that
cross multiple uploads stay outside the runtime mapping. A palette may
still have other verified draws. An edited key affects every use of that
key, including other spells. The sample selector controls the preview.

The direct USA survey recorded 222 actions. Of those, 100 had matching
BMAGIC texture draws. The mapping pass verified 7,023 of 7,475 draw
references and generated 111 sample links across 95 action IDs. The other
five textured actions had no safe sample. The command at ID 80 is disabled
in battle. Recall rolled Frost, and MagicShuffle and Trump rolled Quake in
these recordings. Their resolved archives had no BMAGIC texture upload.
Mind Flay, ID 7, has a verified indexed draw even though the earlier archive
survey had no corresponding region image. Use texture slot 1 and CLUT
(16, 506) in MAGIC008.

### Inferno verification

An isolated test changed palette slot 5 index 1 from `0x0421` to `0x03e0`.
The original and edited archives used the same three Inferno render keys.
The cooked PNGs matched the expected signed RGB changes in all 69,392
selected 4× texels. All remaining texels matched the base. Two Enhanced
runs used 2× internal resolution, 4× textures, separate saves, action 93
and the same input route. Their image loading timelines agreed. At ticks
7,426, 7,490 and 7,590 the edit changed 23,052, 22,590 and 25,537 screen
pixels respectively. At ticks 7,200, 7,362 and 7,690 the two screens
matched. The green test color stays in the scratch override.

After the spell extension, the 135,461-key catalog was checked against all
20 edition catalogs. Every one assigned all 3,634 mapped BMAGIC keys to
the expected owners. The same Inferno edit was cooked independently for
each edition. All 69,392 selected texels per edition matched the expected
clipped RGB delta. The other 898 members of each affected archive were
byte-identical to the base. The 111 linked samples included 74 four-bit
and 37 eight-bit draws. All 251,068 sample pixels matched native RGB and
visibility, including 58,539 transparent pixels.

## Coverage audit

The USA catalog has 620 standalone palette records and 273 palettes embedded
in character sheets. Together they contain 439 distinct payloads and 569,584
indexed words. The export preserves every source. The following counts are
for the tested capture catalog. A source qualifies as mapped with at least
one unambiguous exact match. Individual indices may still have no known use.

| Archive class | Mapped | Export only | Remaining work |
| --- | ---: | ---: | --- |
| WORLD | 399 | 7 | All 200 terrain palettes and 199 actor palettes mapped. AREA199 slot 6 yielded 316 candidate cells without a verified binding. Slots 21 and 22 in areas 030, 089 and 129 still need their own source layout. |
| ETC | 3 | 26 | FIRST slots 8, 9 and 10 cover menu graphics, glyphs and portraits. Eleven additional paired loads plus COMMU02 slot 1, DEMO slot 7, FIRST slot 13 and START slot 6 lack confirmed source-to-key bindings. |
| BMAGIC | 80 | 13 | Verified 5,066 palette-to-key associations over 3,634 distinct keys. Other tables lack matching draw evidence or change black-pixel coverage. |
| BOSS | 0 | 80 | 40 pairs of 256-word and 16-word loads need encounter-specific selectors and captures. |
| BATTLE | 0 | 10 | Five 256-word loads at `0x80036e00`, three 16-word loads at `0x800357e0` and two 256-word loads at `0x80036c00`. |
| SCENARIO | 0 | 2 | SCENA17 slots 3 and 4 need scene-specific placement and captures. |
| Character sheets | 273 | 0 | Separate 32-word palettes for 213 BPLCHAR, 57 PLCHAR and three ETC/START sections. |
| **Total** | **755** | **138** | **454,466 verified source-to-key associations across 122,221 unique render keys.** |

Of those keys, 75,856 occur in multiple palette records. Of the 138 unmapped
records, 34 have identical bytes to a mapped record. Identical colors alone
do not establish which slot a draw used. Ambiguous source indices, unsupported
scripts and missing captures fall back to the existing edition. Preserve
`palettes/bindings/*.json.gz` for the local cooker. The full `index.json` stores samples and usage counts. Rune loads
`swatches.json` first and requests only the selected `records/<sha256>.json`.
The compact catalog is tied to the exact full index. Rebuild them together
after changing source data. Font samples use render-key order, so capture
order no longer moves a sample after the first rebuild.

### Character bindings

Keep `characters.json`, `enemy-sources.json`, native character payloads and
the matching prepared sheets available during export. Publish `sheets.json`
alongside the palette index and regenerate the gallery to enable sheet links.
The character catalog has 456 sheet links, including 183 enemy sheets. For
each enemy, the link follows its first recorded encounter archive and a
verified sample associated with the actual actor selector. Other scenes can
have additional bindings. Actors sharing a script and identical indices can
share one sample. The editor keeps the source slot and script section separate.

For example, `/app/#palettes?id=bplchar_bpld012_s0_slot0&sample=0` opens
young Ryu. The suffix identifies embedded palette 0 of section 0. Archive
slot 7 stores the character payload. The 273 character records preserve
their identities even though there are only 26 distinct 32-word tables.

The matching pass uses the original index tile and unmodified BGR555 words.
A confirmed battle upload sets STP on indices 1 through stride minus one,
including black. It leaves index 0 and indices beyond the upload intact.
The native and battle keys must each pass the exact source digest check.
STP is part of the render key. The PNG swatch grid uses ordinary visibility
alpha and the game retains its own blend behavior.

| Newly indexed character keys | Verified native | Verified battle | Withheld |
| --- | ---: | ---: | ---: |
| Heroes | 17,804 | 11,061 | 0 |
| Dragon forms | 3,142 | 3,143 | 0 |
| Enemies | 23,546 | 22,994 | 557 |

Of the 82,247 added character keys, 81,690 matched. For the other 557,
541 had multiple plausible palette offsets within one archive and 16 read
outside the known 256-word CLUT row. Those keys retain their base artwork.
A reconstructed source match establishes the draw identity. It does not
prove that every animation or battle variant has appeared during gameplay.

In isolated Faithful builds, changing Ryu's embedded index 15 from `0x3d2d`
to `0x7c1f` affected 30 native and 30 battle keys across six archives.
Changing Mage Goo's `world00_area003_slot6` index 220 from `0x32a7` to
`0x7c1f` affected nine native and nine battle keys across two archives.
The tests checked the RGB delta at every 4× pixel and confirmed all other
archive members were byte-identical. These conspicuous test colors are
absent from the base editions.

## Isolated Enhanced playback

After installing the character extension, a separate pair of isolated Enhanced
runs loaded 56 Faithful battle and enemy packs with and without the Mage Goo
overrides above. Both completed 62,000 vblanks with the same seed and image
timeline. At tick 60,900 the override changed exactly 32 pixels in the
enemy region (x 964-971, y 552-555 inclusive). The other 16 sampled frames
matched. This test included both the previous battle archive and a new enemy
archive. The screen comparison alone cannot isolate which archive supplied
that pose.

Before the character extension, the test used the USA disc, the UV-corrected Enhanced Vulkan build, Faithful
4× with 133 texture packs, and `build/routes/yraall-party-shop-battle.txt`.
Each run had its own saves and cache. All four passed 62,000 vblanks with
the same seed and image-load timeline. Comparisons used decoded 1280×960
RGB frames and zero tolerance. Each override was tested separately against
the unmodified Faithful edition.

| Edit | Observed result |
| --- | --- |
| FIRST slot 8, index 199, `0xad6b → 0x901e` | 12 keys in one PK4. At tick 58,700 the changed pixels exactly matched six item, one rod and four lure masks in the shop. All 1,216 changed pixels were inside those masks. The other 22 sampled frames matched the base. |
| WORLD00/AREA001 slot 6, indices 143, 158 and 159 set to `0x7c1f` | 63 keys in eight PK4s. At tick 17,000 the 4,608 changed pixels matched exactly 288 native pixels in actor 11, script section 3, record 5, pose 3. Bounds were x 992-1103 and y 356-503 inclusive. The other 22 sampled frames matched the base. |
| WORLD00/AREA014 slot 6, indices 17, 31, 143, 146, 207, 217, 232, 241, 629, 635, 662 and 670 set to magenta with STP preserved | Negative control. None of the 23 sampled frames changed. Area loading alone does not demonstrate that a specific actor or pose was drawn. |

For a repeatable comparison, replace the launch line above with this run.
Repeat with a new run directory and the `--override` line removed for the base.
Use the same binary and disc for both.

```sh
run=$(mktemp -d)
mkdir "$run/save"
BOF3_SAVE_DIR="$run/save" XDG_CACHE_HOME="$run/save" \
SDL_VIDEO_DRIVER=offscreen SDL_AUDIO_DRIVER=dummy \
python -m studio launch --edition faithful \
  --override "$testroot/shop/packs/faithful-icons-01.zip" \
  -- --headless --fast-cd-load --input build/routes/yraall-party-shop-battle.txt \
  --out "$run/frames" --frames 62000 \
  --shot 1500,17000,19000,24000,30000,43000,44800,47000,52500,52900,53300,53700,54100,54500,54900,55300,55700,56100,56700,57250,58700,61000,61320
```

These captures verify the sampled poses and menu rows. They do not prove
visibility in every scene, edition, animation frame or lighting preset.
