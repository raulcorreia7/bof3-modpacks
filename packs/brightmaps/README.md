# Brightmaps & Lighting Rules

**Category:** `brightmaps` · **Tags:** `lighting`, `emissive`, `materials` · **Conflicts:** none · **Preview:** [Radiance Bleed Fix](https://raulcorreia7.github.io/bof3-previews/?view=tracks&track=radiance-bleed) · [Cinematic Atmosphere](https://raulcorreia7.github.io/bof3-previews/?view=tracks&track=cinematic-atmosphere)

Pure declarative `schema = 1` brightmap rules and legacy-to-modern full-lighting mappings. Zero
copyrighted retail data, textures, or videos are included.

## Contents

- `brightmaps.toml`: Master rule index for all 13 rule files, global flat-white UI/text protection
  defaults, HDR gain clamping bounds, companion map suffixes (`_e.png`, `_brightmap.png`, `_n.png`,
  `_orm.png`), and non-emissive exclusions.
- `mapping.toml`: Legacy-to-modern full-lighting mapping cross-referenced with the built-in
  `bof3-enhanced` area atmosphere presets, binding Radiance Cascades emitters, occluder shadow profiles,
  water and wet-stone reflection zones, weather and particle effects, all 13 rule categories,
  companion brightmap suffixes, HDR emissive gain budgets, and UI paper-white isolation notes.
- `rules/chrysm-crystals.toml`: Dauna Mine chrysm crystals and shards with subtle hue-locked purple amethyst emission.
- `rules/flames-and-lanterns.toml`: Campfires, lanterns, torches, sconces, and braziers.
- `rules/lava-and-embers.toml`: Lava, magma, and volcano embers.
- `rules/beacons-and-windows.toml`: Rhapala lighthouse and glowing windows.
- `rules/scifi-consoles.toml`: Caer Xhan and Myria Station consoles, conduits, and indicators.
- `rules/shrines-and-springs.toml`: Save diaries, healing springs, dragon shrines, and teleporters.
- `rules/battle-spells.toml`: Elemental battle spells (Fire, Frost, Thunder, Holy, Earth, Wind,
  Dragon) with explicit exclusions for non-emissive spells (`Influence`, `Sleep`, `Silence`, and
  related status or utility effects).
- `rules/dragon-forms-and-breath.toml`: Dragon form scale auras, flame/frost/thunder breath attacks,
  and glowing dragon gene gems.
- `rules/boss-cores-and-auras.toml`: Boss energy cores, guardian eyes, phase-transition auras, and
  weakpoint sigils.
- `rules/world-map-and-camp.toml`: Overworld town beacons, shrine markers, camp hearths, and tent
  light spill.
- `rules/hud-ui-and-icons.toml`: Elemental, rare and warning icons share the zero emission
  budget of menus, dialog boxes, borders and fonts.
- `rules/fairies-and-minigames.toml`: Faerie wings and dust, fishing lures and trophy sparkles, and
  minigame marker lights.
- `rules/water-caustics-and-portals.toml`: Sunlit water caustics, bioluminescent cave pools, and
  planar portal rifts.

## Generating companion brightmaps

Point `tools/generate_brightmaps.py` at any folder of user-extracted or artist-authored PNGs:

```sh
make brightmaps INPUT=my-textures OUT=build/brightmaps
python3 tools/generate_brightmaps.py my-textures build/brightmaps --suffix _e --preview
python3 tools/generate_brightmaps.py my-textures build/brightmaps --all-categories --pack mods/brightmaps-all.pk4
```

Passing `--all-categories` generates companion `_e.png` (emissive brightmap), `_n.png` (normal),
and `_orm.png` (occlusion, roughness, metallic) maps plus a deterministic
`brightmaps-report.json` summary report.

## UI and flat-white protection

High-luminance neutral pixels and tokenized UI/text filenames (`ui`, `hud`, `menu`, `font`,
`glyph`, `text`, `textbox`, `dialog`, `window_frame`, `border`, `cursor`) are suppressed so crisp
white UI panels, borders, and dialog text never bloom.

Chrysm crystals, ore, prisms, and shards use subtle, strictly hue-locked purple amethyst emission
with a `0.72` gain ceiling and zero green or cyan washout; paths with non-purple light stay dark.
Active Dragon Genes outside UI use one scale for all linear RGB channels to preserve hue at high
gain. Enhanced bindings use a grayscale strength mask and take color from albedo.

## Terrain and model companions

Run these offline checks from the repository root with your own inputs.

```sh
python3 tools/modernize_assets.py terrain build/supplements --terrain-banks '*.zip' --draws draws --jobs 4
blender -b --factory-startup -t 1 --python-exit-code 1 --python tools/verify_models.py -- models
```

The terrain command checks dimensions and paired normal and ORM keys across all matching
ZIPs. A draw file named `<key>.json` must identify that key in `id`. Every observed
`raw_id` must have a matching `tex-` pair to count as covered. Omit `--draws` if no
records are available. For each unresolved 4x render the tool samples native texel centers
and writes a direct normal and ORM pair to a separate texture ZIP in an empty directory.
Review these generated surfaces before installation because exact keys override raw maps.

The model check expects indexed triangles exported from Blender, four aligned embedded
PNGs, packed ORM, shared UV0 and signed tangents. It checks UV handedness with a cotangent
frame and compares each corner to Blender's MikkTSpace result after triangulation with a
component tolerance of 0.001. Add `--rebake-dir build/rebaked` after the model directory
to write copies with corrected tangent directions. Use one thread for reproducible results
with the same Blender build. Invalid handedness and degenerate UVs require source fixes.
