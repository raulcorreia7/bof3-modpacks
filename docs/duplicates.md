# Finding duplicate art, recolors and sounds

Open **Workspace → Duplicates** in Studio. In a browser, `/app/#duplicates` opens
the texture report. Pick **Animations** and search for `Eye Goo` to see a
six-way recolor of the same movement, including Mage Goo. Select two members
as **A** and **B**. Open a member in Composer to inspect its full timeline.

For textures, start with **Original 1×**. Switch to an installed edition to
check how its treatment changed those two draws. Select **Add** on the IDs
you want, choose **Pack**, then review the selection in **Mix & play** before
using **Set ZIP**. Each runtime key retains its own ownership and edits. The
report never deletes assets, rewrites packs or links one member's edits to
another.

## What the filters mean

| Filter | Evidence | Editing consequence |
| --- | --- | --- |
| **Exact copies** | The decoded pixels, dimensions and available blend information match. Audio compares decoded PCM, sample rate, channel count, sample width, duration and loop points. Prepared files compare their original bytes. | Reuse an edit after checking each owner. Two identical assets can serve different purposes. |
| **Same pixels** | Two original texture PNGs decode identically, but their raw PlayStation STP flags differ. | Keep the blend flags per draw. Check both in the renderer, especially over contrasting backgrounds. |
| **Color swaps** | One reversible mapping of visible RGB colors reproduces every pixel. Transparency and available STP must agree at every position. An animation uses a single mapping across the entire clip. | A common redraw may work with a separate palette for each variant. |
| **Same shape** | The coverage masks match, including transparency and available STP. Internal patterns differ or carry too little evidence for a color swap. Completely opaque and blank masks are excluded. | Use the shape as a search aid. Compare the internal drawing before reusing it. |

A swap requires a repeated color. A solid, opaque tile and a picture with
all unique colors offer too little evidence. Studio compares colors by their
first visible position. It cannot infer whether two identical colors came
from separate hardware palette entries. Use [Palettes](palettes.md) for
verified CLUT slot assignments.

The **Sprite cells** section covers prepared 1× frame positions. It trims
transparent borders so the same drawing can match across different canvas
sizes. **Animations** also compares canvas size, placement, order, timing,
playback direction and loop entry. The prepared PNGs provide coverage. Raw
STP verification applies to Enhanced texture draws.

Exact copies share one representative in a color swap. Color swaps share one
representative in a shape group. A representative can appear in more than one
filter. Keep every member ID when applying an edit to multiple uses.

## Rebuild or export

Run from the mods checkout with the same Python environment as Studio.
The first command publishes `duplicates/` in the project. The second keeps a
separate report for comparison.

```sh
python3 -m studio duplicates "$HOME/bof3-studio"
python3 -m studio duplicates "$HOME/bof3-studio" --out build/validation/duplicates
python3 -m unittest studio.tests.test_duplicates
```

The scanner uses Pillow for image decoding, NumPy for pixel grouping and the
standard library for SHA-256 and streaming WAV reads. It takes its input from
`originals/textures.json` plus the original PNGs and `sources.json` render
captures, `work/t2-prepared/prepared.json`, and the public subset of
`catalog/inventory.csv`. Optional name indexes come from `characters.json`
and `bindings/index.json`. Missing categories are omitted. A stale digest,
changed original PNG, invalid clip range or failed read stops publication
and leaves a previous report intact. Source paths and output files must be
local to their expected directories. Disc files, private extraction slots,
unlisted files and filesystem aliases are excluded from **Prepared files**.

**Export CSV** includes all matches in the selected section. Within one
`group`, the space-separated `corresponding_rgb` lists align by position.
For example, `#FF0000 #00FF00` and `#0000FF #FF0000` map red to blue and
green to red. Apply substitutions simultaneously using the original colors.
Copy the source alpha and blend information unchanged. The lists contain all
visible colors in a swap, including unchanged entries.

For tools, `duplicates/index.json` lists available sections and counts. Each
`<section>.json` contains `items` and `groups`. `members` are zero-based
indexes into that section's `items`. The CSV `group` corresponds to the
one-based position in `groups`. Use the item `id` for long-lived references.
Texture IDs are runtime keys, sprite IDs are `sheet#frame` or `sheet#clip`,
audio IDs identify the original cue or bank sample, and file IDs are project
relative. The optional JSON `swatches` show up to twelve changing RGB colors
in matching order. CSV carries the full correspondence.

## Reference scan

These are counts from a prepared project. **Scanned** counts inputs. The
other columns count groups. The same source can appear in several sections.

| Section | Scanned | Exact copies | Same pixels | Color swaps | Same shape |
| --- | ---: | ---: | ---: | ---: | ---: |
| Textures | 135,461 | 0 | 39,657 | 18,460 | 3,640 |
| Sprite cells | 66,081 | 8,022 | 0 | 2,159 | 730 |
| Animations | 8,184 | 1,259 | 0 | 253 | 62 |
| Audio | 9,349 | 688 | 0 | 0 | 0 |
| Prepared files | 84,433 | 10,033 | 0 | 0 | 0 |

An independent replay applied the CSV mappings across 47,858 texture draws,
5,192 sprite positions and 632 animations. Every target matched byte for
byte. All 39,657 same-pixel texture pairs differed in the original blend
flags. The scan measures native inputs. Later manual edits or model passes
can change these relationships.
