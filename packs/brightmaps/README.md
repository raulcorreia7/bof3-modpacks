# Brightmaps

Pure declarative `schema = 1` brightmap rules and legacy-to-modern full-lighting mappings. Zero
copyrighted retail data, textures, or videos are included.

## Contents

- `brightmaps.toml`: Master rule index, global flat-white UI/text protection defaults, HDR gain
  clamping bounds, and non-emissive exclusions.
- `mapping.toml`: Legacy-to-modern full-lighting mapping cross-referenced with
  `packs/modern-atmosphere/presets/`, binding Radiance Cascades emitters, occluder shadow profiles,
  water and wet-stone reflection zones, weather and particle effects, companion brightmap suffixes,
  HDR emissive gain budgets, and UI paper-white isolation notes.
- `rules/chrysm-crystals.toml`: Dauna Mine chrysm crystals and shards.
- `rules/flames-and-lanterns.toml`: Campfires, lanterns, torches, sconces, and braziers.
- `rules/lava-and-embers.toml`: Lava, magma, and volcano embers.
- `rules/beacons-and-windows.toml`: Rhapala lighthouse and glowing windows.
- `rules/scifi-consoles.toml`: Caer Xhan and Myria Station consoles, conduits, and indicators.
- `rules/shrines-and-springs.toml`: Save diaries, healing springs, dragon shrines, and teleporters.
- `rules/battle-spells.toml`: Elemental battle spells (Fire, Frost, Thunder, Holy, Earth, Wind,
  Dragon) with explicit exclusions for non-emissive spells (`Influence`, `Sleep`, `Silence`, and
  related status or utility effects).

## Generating companion brightmaps

Point `tools/generate_brightmaps.py` at any folder of user-extracted or artist-authored PNGs:

```sh
make brightmaps INPUT=my-textures OUT=build/brightmaps
python3 tools/generate_brightmaps.py my-textures build/brightmaps --suffix _e --preview
```

Pass `--pack mods/brightmaps-custom.pk4` to bundle deduplicated companion maps with `schema = 1`
manifests into a deterministic `.pk4` archive.

## UI and flat-white protection

High-luminance neutral pixels and tokenized UI/text filenames (`ui_`, `hud_`, `menu_`, `font`,
`glyph`, `text`, `textbox`, `dialog`, `window_frame`, `border`, `cursor`) are suppressed so crisp
white UI panels, borders, and dialog text never bloom.
