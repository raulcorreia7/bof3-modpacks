# Choosing a 4× treatment for Enhanced

Start with Revamp on menus, letters and icons. Choose Rework for the
illustrated portrait treatment and check the expression against Legacy 1×.
Keep Clarity, Bicubic and Revamp together when reviewing movement and fields.
Use Ink to check whether a thin glyph reads more clearly at actual size.
Inspect UltraLite on individual details. A global ESRGAN pass changed fine
shapes and color more than those alternatives.

## Installed Revamp revision 4

The 21 December 2026 run compared all 20 editions on 489 inputs across
12 families. The 124 reserved inputs, source hashes and local model hashes
matched the revision 3 run. These are repeat measurements on known examples.
The score estimates deviations from the source. It cannot choose an artist's
preferred finish.

| Reserved-set measure | Revamp 3 | Revamp 4 |
| --- | ---: | ---: |
| Mean RGB error after reducing to native size, out of 255 | 3.80 | 2.88 |
| Combined risk | 0.443 | 0.386 |
| Lettering risk | 1.038 | 0.512 |
| Icon risk | 0.445 | 0.384 |
| Grid concentration | 0.533 | 0.567 |
| Whole characters with an ambiguous or changed match, tested separately | 23 of 145 | 0 of 145 |

The stronger grid is the trade-off for retaining the original shapes.
Clarity still had the lowest mean risk at 0.330. Ink led on reserved
lettering and Remaster on reserved icons. Revamp led on menus. Rework's
icon risk fell from 0.475 to 0.388 with the shared icon pass. Rework
lettering still returned 23 ambiguous or changed matches. Its portraits
retained their previous sample hashes.

Revamp reuses the original glyph masks to fit strokes and edges. Across
1,177 lettering draws, native RGB error fell from 18.86 to 8.77. Mean
absolute drift in integrated glyph weight fell from 10.05% to 3.53%.
The independent character check uses only uniquely matched whole atlas
cells. Fragments and palette duplicates do not inflate its count.

The results below the reproduction instructions document earlier builds,
including Revamp revision 3 and Rework revision 2 on 20 December. Record
both sample and output fingerprints when comparing later passes.

## Reproduce a comparison in ComfyUI

In Studio, open **Workflows**, pick a sample and choose **Export comparison**.
Download **ComfyUI ZIP** for either 4× method. Each ZIP contains one measured
recipe and the selected sample. The current benchmark covers eight samples and
eleven methods. Legacy 1× is a reference. Start with Bicubic to avoid model
dependencies. Model weights and game installation steps are separate.

1. Extract the ZIP. Copy both images from `input/` into your local ComfyUI
   input folder without renaming them. For a neural method, put the named
   weight in `models/upscale_models/` before starting ComfyUI.
2. Keep the two images at native size. Paint color in `<key>.rgb.png`, including
   the padding outside the silhouette. Edit coverage in the alpha channel of
   `<key>.png`, keeping the file RGBA even when opaque. To expose more of the
   image, paint the newly visible colors in the RGB file too.
3. Start ComfyUI. Run the following in the extracted folder to queue the
   bundled request. The **API graph** download and `workflow.api.json` contain
   the raw nodes. The request in `prompt.json` wraps them for the API.

```sh
curl -H "Content-Type: application/json" --data-binary @prompt.json http://127.0.0.1:8188/prompt
```

Open the temporary PNG from node 5 in history to check RGBA coverage. For
touchups to an existing benchmark result, download **RGB edit · 4×** from
Studio, preserve the filename and import it for that render key in the
texture editor. Inspect the result in Enhanced before releasing a pack.
A preview PNG alone cannot encode the game's blend flags.

All methods operate at full strength on the padded RGB image. Three filters
scale directly to 4×. The 2× models finish with 2× bicubic. The 4× models
feed the join directly. The second branch repeats the original mask 4× with
nearest sampling. Keep the mask self-multiply at 0.01 on node 9. It compensates
for floating-point error when the stock PNG writer truncates the twice-inverted
mask to bytes. It does not mix artwork into the color pass.

To refresh the bundles from existing benchmark results without running
inference, set `ROOT` to the Studio workspace and run from the mods directory.

```sh
python -m studio workflows "$ROOT" --web-only
```

Each `workflows/<method>/<sample>.comfy.zip` references its own inputs.
Standalone `workflows/<method>.json` files use the first sample in
`workflows/input/`. Rerun the benchmark if the original art or model weights
change. A web refresh preserves the measured scores and rendered previews.

## Revamp revision 3

Use this version when retaining the shape and color of small details matters
more than smoothing every stair step. The [base RGB filter](../studio/processing/treatment.py)
copies each visible native pixel to the central 2×2 samples of its 4×4 block.
It blends the perimeter toward adjacent colors, favoring the closer diagonal.
One shared RGB scale limits drift without adding halos. The pre-rounding
limit on the block mean is 3 channel levels for interface art and 5 for
portraits, actors, effects and surfaces. A partial STP pixel contributes its
full color. Preblending against black would darken it before the game blends
it again. Transparency and optional coverage are applied separately.

A CPU comparison used 238 source patches and poses with the same padded RGB
inputs. The table measures visible native pixels. Mean and worst errors are
absolute 8-bit channel differences after averaging each 4×4 block. The
center column counts native pixels with any changed central sample. Timing
covers the RGB filter pass only and can vary by machine.

| Treatment | Mean error | Worst error | Centers changed | Local CPU time |
| --- | ---: | ---: | ---: | ---: |
| Revision 2 | 2.071 | 47.06 | 56.51% | 256 ms |
| Bicubic | 3.312 | 56.25 | 93.50% | 58 ms |
| Supersampled trace | 3.074 | 71.50 | 0% | 1,725 ms |
| Revision 3, limit 5 | 1.680 | 5.25 | 0% | 59 ms |

Before authored replacements, the revision 3 base build retained all four
central samples at each of 36,723,128 visible native pixels across 131,463
keys. Mean channel error was 1.677 and the maximum was 5.313. These figures
describe the base filter. Authored lettering, icons and other edited layers
require a separate visual check. Run `python -m unittest studio.tests.test_revamp`
for center, contrast, padding and transparency checks.

## Reproduce the study

Run from the pack source directory with Python 3.11+, NumPy and Pillow. Use the
private Studio folder containing the indexed originals, cooked PK4s, prepared
frames and sprite editions. These commands ran on the local installation.

```sh
/usr/bin/python -m unittest studio.tests.test_benchmark
OPENBLAS_NUM_THREADS=1 /usr/bin/python -m studio benchmark --count 48
```

[The benchmark](../studio/processing/benchmark.py) reads existing files. It does not start
ComfyUI, install a mod, load a model into memory for inference or alter a game
file. Use `--root` for another workspace and `--output` for a fresh report folder
outside it. Repeat `--family` to narrow a run. Reuse an output directory only to
refresh the named reports. A shorter run leaves other family files in place.

Results go to `build/validation/model-study/`. Keep the contact sheets private
with your extracted game data.

| File | How to use it |
| --- | --- |
| `summary.json` | Check candidate order, weights, sample counts, checkpoint filenames and SHA-256 values of model files available during the audit. |
| `<family>.json` | Inspect mean metrics, mean risk, 90th percentile risk, paired differences from Bicubic, sample IDs, cohort indices and fingerprints. |
| `<family>-held.png` | Compare the first reserved case across all 20 editions at equal scale. |
| `<family>-stress.png` | Inspect the selection case with the highest risk in either Revamp or Rework. This deliberately highlights a difficult case. |
| `<family>-review.png` | Review all reserved cases against the original, Bicubic, Revamp, Rework, the selection leader, ESRGAN and UltraLite. Duplicate columns appear once. |
| `glyphs.json`, `glyphs-review.png` | Check the independent whole-character test below. Amber labels identify a change or tie among the displayed editions. |

Contacts enlarge small crops by whole pixels. Larger images shrink to fit with
Lanczos. All measurements use unresized source and 4× output data.

## Earlier Revamp revision 3

All 20 editions were measured again on 489 inputs across 12 families. Of
these, 365 were used for selection and 124 were reserved. Sample IDs, source
fingerprints, reserved indices and local weight hashes matched the revision 2
run. Only Revamp changed its decoded output fingerprint in each family.
This is a repeated comparison on known examples. See the [complete table](#installed-editions-compared-with-nearest-neighbor-enlargement)
for every method.

Across the 124 reserved images, Revamp’s mean native RGB error fell from
4.20 to 3.80 and mean chroma error fell from 1.79 to 1.41. Strong edges
retained 86.9% of their original contrast, up from 85.3%. The cost is a
more visible pixel grid. Grid concentration rose in every family and the
mean rose from 0.380 to 0.533. This raised combined risk from 0.423 to
0.443. Clarity gave the lowest mean risk at 0.330. The glyph test still
flagged 23 of 145 characters for both Revamp and Rework.

| Family | Reserved | Revamp risk, R2 → R3 | Lowest reserved risk |
| --- | ---: | ---: | --- |
| Lettering | 12 | 1.054 → 1.038 | Ink |
| Icons | 12 | 0.475 → 0.445 | Remaster |
| Menus | 12 | 0.239 → 0.212 | Revamp |
| Title | 4 | 0.405 → 0.469 | UltraLite |
| Portraits | 6 | 0.301 → 0.335 | Clarity |
| Map | 12 | 0.334 → 0.393 | Clarity |
| Terrain | 12 | 0.275 → 0.352 | Clarity |
| Fields | 12 | 0.301 → 0.371 | Clarity |
| Battle | 12 | 0.343 → 0.349 | Clarity |
| Lighting | 6 | 0.383 → 0.380 | UltraLite |
| Characters | 12 | 0.508 → 0.509 | Remaster |
| Enemies | 12 | 0.369 → 0.397 | Clarity |

### Playback and preview checks

Seventeen matching story ticks had byte-identical 320×240 original captures
between runs. Comparing each 1280×960 render to its own native control with
the same measurement function gave the following frame means.

| Render | Native RGB error | Edge contrast kept | Grid |
| --- | ---: | ---: | ---: |
| Bicubic | 3.254 | 73.7% | 0.159 |
| Clarity | 2.826 | 78.1% | 0.219 |
| Revamp revision 2 | 2.940 | 75.8% | 0.247 |
| Revamp revision 3 | 2.792 | 76.7% | 0.315 |

Revision 3 reduced RGB error on all 17 frames and retained more strong
edge contrast on 12. These captures include compositing and edited art.
They do not isolate the filter or measure flicker. The reserved map,
terrain and field crops individually averaged slightly higher RGB error
and stroke loss in revision 3. Compare Clarity where smoother scrolling
matters.

All 7,860 texture previews matched the decoded pack RGBA including coverage.
The remaining 1,920 outputs were measured directly from sprite previews.
A separate RTX 5090 check reran each of eight neural methods through
[Studio’s local inference path](../studio/processing/networks.py) on the first reserved
case per family. Across 96 pairs, alpha matched exactly. The largest visible
channel difference was 2 levels out of 255 and median per-image RGB error
was 0.010. Only 17 outputs matched byte for byte after decoding. Keep the
installed fingerprints when reproducing the scores.

The Workflows page reports a separate eight-input comparison. Its 88
downloadable API graphs matched the generated recipes and the served
metrics matched the saved JSON. Revamp is a Studio treatment, outside
that set of ComfyUI graphs.

## Historical revision 2 results on the original samples

Use the same sample count and a separate output directory to compare builds.

```sh
OPENBLAS_NUM_THREADS=1 python -m studio benchmark --count 48 \
  --output build/validation/character-stage/model-study-r2
```

All 489 sample IDs, source fingerprints and reserved indices matched the first
run. The other 18 editions retained identical decoded image fingerprints for
each family. This comparison uses the original held examples again, so it
measures the effect on known examples. Lower mean risk indicates closer
agreement with the source under the scoring rules below.

| Family | Held | Revamp original → revision 2 | Rework original → revision 2 |
| --- | ---: | ---: | ---: |
| Lettering | 12 | 1.057 → 1.054 | 1.072 → 1.072 |
| Icons | 12 | 1.379 → 0.475 | 1.634 → 0.475 |
| Menus | 12 | 0.238 → 0.239 | 0.476 → 0.377 |
| Title | 4 | 0.322 → 0.405 | 0.475 → 0.415 |
| Portraits | 6 | 0.522 → 0.301 | 0.404 → 0.605 |
| Map | 12 | 0.458 → 0.334 | 0.355 → 0.327 |
| Terrain | 12 | 0.429 → 0.275 | 0.305 → 0.256 |
| Fields | 12 | 0.438 → 0.301 | 0.346 → 0.303 |
| Battle | 12 | 0.369 → 0.343 | 0.533 → 0.401 |
| Lighting | 6 | 0.513 → 0.383 | 0.489 → 0.464 |
| Characters | 12 | 0.569 → 0.508 | 0.626 → 0.624 |
| Enemies | 12 | 0.467 → 0.369 | 0.434 → 0.426 |

Use **Revamp** for a restrained upgrade. On fields, its mean held color error
fell from 2.046 to 0.620 and its native-scale RGB error fell from 3.498 to
1.102. Check title edges separately. Only four title examples were held and
Revamp’s mean risk increased there. Both editions kept the same counts of
ambiguous or changed glyph template matches, 23 of 145 each.

Use **Rework** for a more illustrated look. Its portrait score reflects a
larger departure from the original in revision 2. In the held portrait
`40x48-3da434cd31f25453`, Rework gives the open eye a dark pupil and glint
where ESRGAN leaves an almost flat blue iris. In `36x40-a22eed682c6c97ec`,
Rework gives the face and hair continuous, sharply outlined contours. Check
the new expression before choosing this version. Clarity and Revamp retain
more of the original facial shading. The visual review covers six held faces.

## Character pack results with revision 2

The [actor staging tool](../studio/actors/character_stage.py) prepared 97 additional
archives per edition. These contain individual sprite cells used in the game.
The complete poses in the original study below answer a different question.
For example, a highlight can straddle two cells but remain intact on a whole
sprite sheet.

With the stage and its plan intact, use the following command from `mods`.

```sh
stage=build/validation/character-stage
OPENBLAS_NUM_THREADS=1 python -m studio benchmark --actor-stage "$stage" \
  --workers 6 --output "$stage/model-study"
```

All **82,247 render keys** entered the check. The benchmark scores each group
of visually identical palette variants once after checking source and shipped
images. The native keys stay separate for runtime blending. This leaves 45,520
distinct cells and **910,400 scored comparisons** over 20 editions. Every
fourth cell in each family's plan order went into the held set before scoring.
These cells can come from the same character as those in the selection set.
The review sheets show 12 evenly spaced held examples per family. The JSON
includes the corresponding indices, image IDs and the highest-risk selection
example for Revamp or Rework.

Mean held risk is lower for stronger agreement with the source. UltraLite,
Clarity and Revamp also occupied the top three places in that order on each
selection set.

| Family | Keys | Cells | Held | UltraLite | Clarity | Revamp | Bicubic | Rework | ESRGAN |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Heroes | 28,865 | 18,133 | 4,534 | 0.360 | 0.362 | 0.371 | 0.421 | 0.462 | 0.848 |
| Forms | 6,285 | 3,143 | 786 | 0.324 | 0.338 | 0.344 | 0.365 | 0.394 | 0.663 |
| Enemies | 47,097 | 24,244 | 6,061 | 0.322 | 0.334 | 0.342 | 0.369 | 0.405 | 0.719 |

- On `heroes-08/8x8-5e2bae79b259f48a.png`, UltraLite draws a blue ring
  around a four-pixel gold motif. ESRGAN almost erases the gold. Clarity
  and Revamp keep its four distinct lobes without the added ring. Prefer these
  for tiny, high-contrast markings.
- In `forms-01/16x16-2a781d023e8942c9.png`, check the thin green accent
  over violet. Anime turns it pale and SPAN breaks it into colored speckles.
  Revamp and Clarity preserve the local contrast.
- In `enemies-01/16x16-07cbc993bdfca0f0.png`, UltraLite and Rework smooth
  two pale ridges into continuous lines. ESRGAN and Illustration add rough
  texture. Compare the smoother versions in assembled poses and inspect the
  nearest joints before choosing a whole enemy pack.

## Original installed editions before revision 2

The study compared **489 unique samples within their respective families** across
20 installed editions, giving **9,780 comparisons**. It reserved 124 samples
before ranking. Each row reports the lowest mean risk in the selection set,
then the measured results on the reserved set. Three runs produced identical
sample lists, output fingerprints and rankings. The neural column considers only
the eight standalone networks. Lower scores mean less change under the six
checks below. A small score difference can be visually insignificant.

| Family | All / held | Selection leader | Held leader | Held neural leader | Bicubic | Revamp | Rework | ESRGAN |
| --- | ---: | --- | --- | --- | ---: | ---: | ---: | ---: |
| Lettering | 48 / 12 | Ink 0.246 | Ink 0.264 | AniPLK 0.326 | 0.377 | 1.057 | 1.072 | 0.493 |
| Icons | 48 / 12 | Ink 0.330 | Remaster 0.333 | UltraLite 0.446 | 0.500 | 1.379 | 1.634 | 1.039 |
| Menus | 48 / 12 | Revamp 0.259 | Revamp 0.238 | UltraLite 0.331 | 0.377 | 0.238 | 0.476 | 0.770 |
| Title | 14 / 4 | Revamp 0.264 | Revamp 0.322 | UltraLite 0.341 | 0.413 | 0.322 | 0.475 | 0.604 |
| Portraits | 22 / 6 | Clarity 0.284 | Clarity 0.287 | UltraLite 0.343 | 0.360 | 0.522 | 0.404 | 0.858 |
| Map | 48 / 12 | Clarity 0.306 | Clarity 0.311 | UltraLite 0.319 | 0.326 | 0.458 | 0.355 | 0.683 |
| Terrain | 48 / 12 | Fusion 0.238 | Clarity 0.244 | UltraLite 0.317 | 0.262 | 0.429 | 0.305 | 0.575 |
| Fields | 48 / 12 | Clarity 0.302 | Clarity 0.272 | UltraLite 0.313 | 0.296 | 0.438 | 0.346 | 0.653 |
| Battle | 48 / 12 | Clarity 0.357 | Clarity 0.339 | UltraLite 0.391 | 0.407 | 0.369 | 0.533 | 0.847 |
| Lighting | 21 / 6 | UltraLite 0.371 | UltraLite 0.368 | UltraLite 0.368 | 0.466 | 0.513 | 0.489 | 0.843 |
| Characters | 48 / 12 | Clarity 0.408 | Remaster 0.436 | UltraLite 0.536 | 0.591 | 0.569 | 0.626 | 0.941 |
| Enemies | 48 / 12 | Clarity 0.356 | Clarity 0.357 | UltraLite 0.387 | 0.416 | 0.467 | 0.434 | 0.702 |

Clarity led on six held families. UltraLite had the lowest risk of the eight
standalone networks on eleven. Neither result settles readability, artistic
appeal or motion quality. On terrain, UltraLite’s median paired difference from
Bicubic was positive despite its lead among the networks. On fields, its median
was slightly negative even though its mean risk was higher. Review the
individual tiles, especially outliers.

### Decisions from visual inspection

- **Text and numbers.** Keep authored strokes. The lowercase message `w`
  (`8x12-ebb8d3f1acc7c2e6`) retains distinct stems and valleys in Revamp and
  Rework. Bicubic softens the intersection. The highest-risk crop
  `2x12-3a061b8fba8263a8` is the right two columns of a message `g`, verified
  with [the atlas matcher](../studio/artwork/typeface.py). Individual strips can change
  radically when a whole curve is rebuilt. Check the complete word, item count
  and punctuation at the intended display scale.
- **Icons and menus.** The bag and down arrow in `16x16-43b0aafedb6afa87` remain
  recognizable with authored shading. The new specular bands are stronger than
  the original. Preserve the arrow, bag outline, local color ramp and one-pixel
  negative spaces. Use Ink or Remaster as a conservative fallback. Keep the
  restrained Revamp menu and title treatment. Test narrow borders beside text.
- **Portraits.** Rework resolves long hair contours on
  `36x40-a22eed682c6c97ec` but smooths the exposed eye. ESRGAN deepens outlines
  and changes shading. Compare the eye, pupil, brow and mouth at native size,
  then inspect 4×. Use local edits to retain those landmarks.
- **Characters and enemies.** In `plchar_pl578-s0/0058.png` Rework joins some
  orange costume marks, while the larger `enemy_148_00-s0/0003.png` tolerates
  more smoothing on wings and horns. Start with Clarity and Remaster. Compare
  UltraLite or Rework on larger cels. Check the adjacent poses and loop seam
  in Characters with the original timing, pivot and canvas.
- **Map, terrain and field art.** On `16x16-8e156171179f95b1`, UltraLite and
  Rework draw diagonal detail beside a stepped cutout. The held field draw
  `64x32-a1691142b34b144d` mixes rocks with straight-edged panels. Keep low
  contrast map transitions intact, favor Clarity or Fusion on terrain, and
  inspect joined quads and atlas boundaries in the 3D map and field capture.
- **Lighting and battle.** Compare UltraLite on the candle body in
  `16x24-c7f95e81e3019c69`. Preserve the source flame silhouette and inspect
  emission separately with brightmaps enabled. On `24x8-9ef320a8c073d9b8`
  learned methods merge several bright spots. Avoid inferring emission from
  newly bright pixels. Check additive and semitransparent draws in motion.

### Original proposals before revision 2

These are proposed trials. The scores above describe the installed editions
before any new tuning.

1. For [Revamp](../studio/revamp.py), retain the interface path. On fields and
   terrain compare the original [world treatment](../studio/processing/treatment.py)
   against a version without its 1.075 saturation multiplier and with reduced
   contrast gain. Check that the added texture survives without recoloring sky,
   skin or vegetation.
2. For [Rework](../studio/processing/rework.py), compare Clarity to the existing HD base.
   Keep the learned residual mainly in luminance, reduce its gain along
   transparent borders and flat regions, and constrain overshoot against nearby
   source values. Check fine eye and costume details manually. Preserve the
   authored override when it exists.
3. Re-run the same sample list against a separate build, check the per-family
   tails and compare moving captures. Reserve a fresh set of areas and
   characters for final review after tuning against this study.

## What the tests measure

For textures the benchmark reads `media/render` from the installed PK4 and
applies a same-pack `media/coverage` mask at the Enhanced threshold of 128.
Otherwise it repeats the original alpha at 4×. This avoids measuring a preview
that lacks the authored silhouette. For sprite cels it crops each original
prepared frame to visible bounds, uses canonical filenames from `frames.json`,
and compares `sprite-editions`. Bicubic uses the existing `frames` output.
See [sprite preparation](../studio/actors/sprites.py).

A stable SHA-256 ordering rotates through packs or sprite prefixes. Each sheet
contributes at most one pose. Empty crops, fewer than four visible pixels,
nearly flat opaque draws and duplicate visible RGBA content within each family
are skipped. The cap is 48 per family. Every fourth accepted example beginning
at index zero is reserved. Packs follow first capture, so the menu group can
contain character details. Fields include several area and route groups,
battle includes party UI, menus include shop draws, and terrain includes wide
captures. Characters cover the `plchar` and `bplchar` prefixes. Enemies use
`enemy`. The selection balances coverage across packs rather than play time.
Related frames or assets can share an art style across cohorts. A held sample
was excluded from selection ranking, but its training history is unknown.

The code uses 8-bit display RGB, weighted by alpha. Box averages of each 4×4
cell give a native-size comparison. Black and white backgrounds expose both
bright and dark transparency errors.

| Metric | Definition and limit | Budget |
| --- | --- | ---: |
| `cycle` | Mean absolute channel error after reduction against the native source, averaged over both backgrounds. A new pattern can average away. | 12 |
| `chroma` | Mean magnitude of Cb and Cr errors from premultiplied RGB, normalized by total source alpha. This is a color drift proxy in byte units. | 5 |
| `shape` | One minus the intersection over union of native and reduced silhouettes at alpha ≥128. Opaque textures get zero. Internal shapes rely on the other checks. | 0.10 |
| `stroke` | Fraction of native signed luma contrast lost on horizontal and vertical steps of at least 32. Reversals incur full loss. It detects softened strokes without testing word recognition. | 0.25 |
| `excursion` | Mean 4× luma outside the corresponding 3×3 source range. It flags halos and unsupported contrast, but can miss invented detail within the range. | 2 |
| `grid` | Excess fraction of 4× luma variation crossing native pixel boundaries, above 0.25 and rescaled to 0–1. It flags possible stepping. Hard silhouettes and intentional pixel art also score high. | 0.30 |

Risk is the weighted mean of metric divided by budget. The weights in table
order are **20/10/25/30/10/5** for lettering, icons and menus,
**20/20/25/15/10/10** for portraits, battle, lighting and both sprite families,
and **25/20/10/15/15/15** for other art. These are explicit review priorities.
They carry no pass threshold. Every sampled asset receives equal weight.
`bicubic_delta_quartiles` gives the 25th, 50th and 75th percentiles of
per-sample risk minus Bicubic risk. A negative value favors that edition.
The benchmark does not estimate runtime cost, temporal stability, shader
effects, PS1 blend behavior or objective accuracy against unknown original
high-resolution paintings.

**Whole-glyph check.** Exact RGBA matches identified 145 distinct full glyphs
with one atlas label each. The set includes 12 ASCII, 11 compact, 10 digit,
72 message and 40 small cells. Each output is reduced and compared to every
same-size glyph of that face by mean absolute luma difference on both
backgrounds. Revamp and Rework each changed or tied the nearest native
template in 23 cases. The other editions had zero. No two tested characters
in the same face and size produced identical visible output in any edition.
Flagged compact 3, 5 and 9 and small N and W remain distinguishable on the
4× review sheet. This check is sensitive to stylistic changes. Confirm the
actual text with a reader before accepting a new font.

## Models, evidence and licenses

[Studio’s model registry](../studio/processing/networks.py) names eight checkpoints.
The 2× networks finish at 4× with bicubic interpolation. The measured edition
includes this final pass. Authored overrides, the input crop and the coverage
policy can all influence the score.

[ESRGAN](https://arxiv.org/abs/1809.00219) uses perceptual texture
reconstruction with adversarial training. Studio’s `esrgan` label selects
**Real-ESRGAN x4plus**. Its [authors trained on synthetic degradations](https://arxiv.org/abs/2107.10833).
A palette boundary or deliberate dither can resemble damage to such a model.
[Blau and Michaeli](https://arxiv.org/abs/1711.06077) explain why minimizing
distortion and perceived naturalness can disagree. The [NTIRE 2026 4×
challenge](https://github.com/zhengchen1999/NTIRE2026_ImageSR_x4) separates
restoration and perceptual rankings for bicubic degradation. Its high-resolution
targets make PSNR and other paired comparisons possible. Here we can directly
test only what survives reduction and what an artist can verify.

The following terms identify the published source or model card and the
scope of the evidence. Keep model weights outside mod archives. Verify terms
for the exact checkpoint, any conversion and the planned use before sharing
anything. The model license alone establishes no rights to the underlying
game art.

| Edition | Native checkpoint and intended use | Local interpretation and published terms |
| --- | --- | --- |
| ESRGAN | [RealESRGAN_x4plus](https://github.com/xinntao/Real-ESRGAN/blob/master/docs/model_zoo.md), general 4× restoration | Try a dense painted surface in isolation. Excessive contrast on tiny faces, menus and details. Upstream [repository license is BSD-3-Clause](https://github.com/xinntao/Real-ESRGAN/blob/master/LICENSE). The local conversion has no independently verified grant. |
| Anime | [RealESRGAN_x4plus_anime_6B](https://github.com/xinntao/Real-ESRGAN), 4× anime illustration with six RRDB blocks | Preview large inked shapes. The standalone model scored poorly on small draws. Rework blends it with UltraLite. Same upstream repository terms and conversion caveat. |
| Illustration | [IllustrationJaNai V1 DAT2 190k](https://github.com/the-database/MangaJaNai/releases), color illustration at 4× | Compare portrait shading against UltraLite. The [repository](https://raw.githubusercontent.com/the-database/MangaJaNai/main/LICENSE) says CC BY-NC 4.0, while the [specific community entry](https://openmodeldb.info/models/4x-IllustrationJaNai-V1-DAT2) lists CC BY-NC-SA 4.0. The exact weight terms remain unresolved. |
| UltraSharp | [Kim2091 UltraSharpV2](https://huggingface.co/Kim2091/UltraSharpV2), 4× DAT2 general restoration | Try broad painted materials and portrait shading. Check texture invented near silhouettes. Author model card lists CC BY-NC-SA 4.0. |
| UltraLite | [UltraSharpV2 Lite](https://huggingface.co/Kim2091/UltraSharpV2), 4× RealPLKSR | Useful second opinion for cels, portraits and lamps. Inspect fine seams. Same model card and CC BY-NC-SA 4.0. |
| AniDAT | [AniSD DC DAT2 97500](https://github.com/Sirosky/Upscale-Hub/releases), 2× restoration of standard-definition animation | Compare at native 2× for older animation and sprites. Strong alteration of small colored icons at 4×. [Author repository](https://raw.githubusercontent.com/Sirosky/Upscale-Hub/main/LICENSE.md) and [suite listing](https://openmodeldb.info/models/2x-AniSD-Suite) indicate CC BY-NC 4.0. |
| AniPLK | [AniSD RealPLKSR 140K](https://github.com/Sirosky/Upscale-Hub/releases/tag/AniSD-RealPLKSR), 2× animation restoration | Worth a 2× portrait comparison. Its low glyph risk does not guarantee clear punctuation. Same AniSD terms. |
| SPAN | [TNTwise ModernSpanimation V1](https://github.com/TNTwise/Models/releases), 2× compressed animation restoration | Compare on encoded animation only after checking color. The author describes color-shift improvements in V1.5. V1 release lists MIT. |

All eight local SHA-256 values match the adjacent remaster workspace’s
`manifest.json` pins. Independent file-page checks matched the author’s
[UltraSharp](https://huggingface.co/Kim2091/UltraSharpV2/blob/main/4x-UltraSharpV2.safetensors)
and [UltraLite](https://huggingface.co/Kim2091/UltraSharpV2/blob/main/4x-UltraSharpV2_Lite.safetensors)
files and the community conversions of
[Real-ESRGAN](https://huggingface.co/easygoing0114/AI_upscalers/blob/main/RealESRGAN_x4plus.safetensors),
[Anime](https://huggingface.co/easygoing0114/AI_upscalers/blob/main/RealESRGAN_x4plus_anime_6B.safetensors),
[AniDAT](https://huggingface.co/AshtakaOOf/safetensored-upscalers/blob/main/dat/2x_AniSD_DC_DAT2_97500.safetensors),
[Illustration](https://huggingface.co/AshtakaOOf/safetensored-upscalers/blob/main/dat/4x_IllustrationJaNai_V1_DAT2_190k.safetensors)
and [SPAN](https://huggingface.co/AshtakaOOf/safetensored-upscalers/blob/main/span/2x_ModernSpanimationV1.safetensors).
An [alternate Anime file](https://huggingface.co/AshtakaOOf/safetensored-upscalers/blob/main/real-esrgan/RealESRGAN_x4plus_anime_6B.safetensors)
has a different digest. The local Anime file matches [the existing Faithful
recipe](faithful.md#rebuild-locally). The AniPLK upstream digest remains
unverified outside the local manifest. A model filename, repository-wide conversion label
or matching local digest cannot establish which bytes produced an earlier
installed pack. For exact reproduction retain the cooking manifest with
checkpoint hashes, preprocessing and software versions.

### What else to try

The following are candidates for a controlled comparison. They did not receive
a score in this benchmark.

| Use | Candidate and next check |
| --- | --- |
| Deliberate pixel art | [Kopf and Lischinski’s shape reconstruction](https://johanneskopf.de/publications/pixelart/) resolves ambiguous connections before tracing curves. Compare hand-checked topology on diagonals and glyph counters. The [PixelPerfectV4](https://openmodeldb.info/models/4x-PixelPerfectV4) and [Rebout](https://openmodeldb.info/models/4x-Rebout) community entries target sprites. They list WTFPL and CC BY-NC-SA 4.0 respectively. Confirm author provenance before use. |
| Large maps and still illustrations | Compare [SwinIR](https://arxiv.org/abs/2108.10257) or [HAT](https://github.com/XPixelGroup/HAT) on complete drawings or stitched neighborhoods. Both [SwinIR’s code](https://github.com/jingyunliang/swinir) and the HAT repository list Apache-2.0. Check each weight separately. For speed comparisons keep crop size fixed across [DAT](https://arxiv.org/abs/2308.03364), [PLKSR](https://github.com/dslisleedh/PLKSR) and [SPAN](https://arxiv.org/abs/2311.12770). |
| Continuous movie frames | Compare [BasicVSR++](https://arxiv.org/abs/2104.13371) for temporal alignment, or [SeedVR2](https://github.com/ByteDance-Seed/SeedVR) for offline restoration. The [Comfy SeedVR2 files](https://huggingface.co/Comfy-Org/SeedVR2) list Apache-2.0. Check flicker, cuts, faces and frame synchronization. Independent sprite poses have different timing and geometry. |
| Optional display filter | [ArtCNN](https://github.com/Artoriuz/ArtCNN) and [Anime4K](https://github.com/bloc97/Anime4K) are MIT-listed options for anime playback. Test latency, HUD exclusion and doubled edges on a separate display pass. |
| Artist-directed imagery | [PASD](https://github.com/yangxy/PASD) has Apache-2.0 project code and uses diffusion priors. Check underlying weight terms. [Qwen-Image 2.1](https://huggingface.co/Qwen/Qwen-Image-2.1/blob/main/LICENSE) carries a research license. Keep generative experiments isolated and inspect every altered landmark. |

The adjacent remaster workspace’s `WORKFLOWS.md` records a different 105-job
2× trial. AniSD DC DAT2 minimized its mean OKLab color difference on 11 sprite
frames and 12 terrain pages. AniSD RealPLKSR led on 12 portrait records. That
trial used wavelet correction, a Lanczos reference, exact alpha and different
inputs. Its results support a separate 2× workflow. They cannot be combined
numerically with the installed 4× rankings here.

## Installed editions compared with nearest-neighbor enlargement

For redrawn text and symbols with restrained color changes, start with
**Revamp**. Compare **Clarity** where color or small edge details matter most.
**Rework** offers a larger change for portraits and painted scenes. Use
**UltraLite** as a second opinion on individual cells. A single network can
change the meaning of a small icon.

The reference here is each original enlarged fourfold by nearest neighbor,
before any display filter or lighting. The study pools **124 reserved images**
across the original 12 families. For each edition, weight
each family’s `held` means by the number of `held_indices` in its JSON.
The separate actor pack study uses a different set of cells.

| Edition | 4× change | Native RGB error | Chroma error | Edge contrast kept | Overshoot |
| --- | ---: | ---: | ---: | ---: | ---: |
| Original nearest | 0.00 | 0.00 | 0.00 | 100.0% | 0.00% |
| Faithful | 6.04 | 3.72 | 2.33 | 85.0% | 1.64% |
| Revamp R3 | 4.39 | 3.80 | 1.41 | 86.9% | 0.23% |
| Remaster | 1.95 | 1.84 | 1.43 | 92.6% | &lt;0.01% |
| HD | 6.04 | 4.41 | 2.79 | 81.7% | 0.04% |
| Rework | 7.68 | 5.42 | 2.95 | 81.7% | 1.58% |
| Bicubic | 6.74 | 3.92 | 2.54 | 83.1% | 2.06% |
| Lanczos | 6.94 | 3.59 | 2.37 | 84.3% | 2.82% |
| Contours | 5.77 | 5.10 | 3.37 | 78.6% | 0.01% |
| Fusion | 7.14 | 3.47 | 2.69 | 90.3% | 6.30% |
| Ink | 2.89 | 2.53 | 1.69 | 89.0% | 0.01% |
| Silk | 6.60 | 5.13 | 3.40 | 78.0% | 0.63% |
| Clarity | 4.78 | 2.92 | 1.85 | 87.7% | 0.04% |
| Anime | 13.56 | 9.63 | 8.29 | 83.6% | 14.03% |
| ESRGAN | 11.49 | 8.25 | 7.62 | 85.1% | 11.08% |
| Illustration | 10.44 | 3.92 | 3.68 | 92.5% | 9.94% |
| UltraSharp | 7.51 | 3.97 | 2.45 | 84.4% | 3.27% |
| UltraLite | 8.24 | 3.57 | 2.02 | 85.5% | 4.22% |
| AniDAT | 7.56 | 4.65 | 6.04 | 88.6% | 4.67% |
| AniPLK | 7.68 | 3.94 | 4.79 | 91.7% | 6.35% |
| SPAN | 9.85 | 7.80 | 7.81 | 82.7% | 7.53% |

`change` measures mean absolute luma difference from the nearest reference
on the 0–255 scale at 4×. Native RGB and chroma error use the reduced image.
Edge contrast kept is `100 × (1 − stroke)`. It measures how much of a strong
original transition survives reduction. It cannot tell whether a redrawn
letter reads correctly. Overshoot (`halo_rate`) counts the fraction of luma
samples more than eight levels outside the original 3×3 neighborhood’s range.
Both new measurements average black and white backdrops and leave the risk
score unchanged. A high overshoot rate warrants inspection for halos. A
deliberate new highlight or dark outline can also raise it.

### Where to look in the comparison sheets

- **Menu text and item slots.** Revamp retained 97.2% of menu edge contrast
  with less than 0.01% overshoot. Check complete words separately from the lettering
  strips. In shield `16x16-385fa76e7c1bdf66`, the Revamp cross still has two
  arms. ESRGAN turns it into a vertical highlight. Icon overshoot averaged
  less than 0.01% for Revamp and 30.54% for ESRGAN.
- **Portraits.** The six faces averaged less than 0.01% overshoot in Revamp, 3.05%
  in UltraLite and 12.20% in Rework. Inspect the expression and hair outline
  before choosing the more illustrated version. A darker pupil alone can
  contribute to that difference.
- **Fields, terrain and map.** Across 36 examples, Revamp retained 91.9% of
  strong edge contrast and changed luma by 1.56 levels. Rework changed it
  by 3.71 and retained 86.8%. Try Rework on broad surfaces if the Revamp
  difference looks subtle. Check adjacent tile seams at the same camera.
- **Battle and lighting.** In `24x8-9ef320a8c073d9b8`, compare the separate
  light spots below the blue arc. Battle overshoot averaged less than 0.01% for Revamp
  and 16.22% for ESRGAN. Inspect the brightmap and radiance toggles in a
  matched scene before attributing a brighter pixel to an emitter.
- **Character and enemy poses.** Across 24 poses, Revamp retained 79.1%
  of strong edge contrast and Clarity retained 76.1%. Check the orange costume markings in
  `plchar_pl578-s0/0058.png` against Anime’s larger color blocks. Test the
  full sequence in motion before selecting a pose treatment.
