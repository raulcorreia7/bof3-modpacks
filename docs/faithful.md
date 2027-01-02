# Faithful 4x for Breath of Fire III Enhanced

Open `index.html` in the local release folder to search 122 texture packs, select a terrain
area, or open the 15-scene comparison. The optional display preset is a separate archive.
The source kit contains only code, instructions and the area capture recipe.

## Install

Use Enhanced with the texture-only manifest fix (`17774e2` or later). Older builds can silently
skip these packs. Use the Vulkan renderer. Copy your choice of `faithful-*.zip` files into `mods/`
beside the executable, then enable them in **System -> Mods**. Leave the archives zipped.

Enable **Faithful 4x** for 2x internal resolution and 4x texture scaling on all eligible
surfaces. To keep another display profile, skip that preset and set texture scaling to **4x**
and the texture policy to **All** yourself. Other scales bypass replacements. Disable any
older combined UI upscale to avoid overlapping keys. Overlay themes are retired and new pack
releases omit them. Remove an existing `themes.pk4` from your own installation to retire them.

Install all numbered parts of a group for the broadest coverage, or select individual parts.
Every part works on its own. Shared textures live in the first group that encountered them.
The renderer scales unmatched textures with its built-in scaler. Disable a pack to revert it.
No scripts, game balance edits, or save changes are required.

## What the USA build covers

| Filename group | Textures | First appearance or source                           |
| -------------- | -------: | ---------------------------------------------------- |
| lettering      |    1,201 | Font page, including small interface symbols         |
| title          |       14 | Title art and prompts                                |
| menus          |      116 | Load, configuration and new game                     |
| party          |       60 | Party menu pages                                     |
| shop           |       34 | Buying and selling                                   |
| dauna          |    2,975 | Mine, encounters and train sequence                  |
| woods          |    2,307 | Cedar Woods and Rei's house                          |
| map            |      293 | Yraall world map                                     |
| mcneil         |      379 | Village and road                                     |
| battle         |      907 | Encounter and battle sequence                        |
| camp           |    1,391 | Camp, saves, Mt. Glaus and game over                 |
| journey        |    3,845 | Additional camp routes, inn, forest and battles      |
| glaus          |      301 | Additional Mt. Glaus and game-over routes            |
| areas          |    7,728 | Additional field samples grouped by area range       |
| terrain        |   26,489 | Additional disc-derived terrain keys across 200 maps |

The release has 48,040 distinct keys. Of those, 21,551 were captured in Enhanced. The
terrain decoder derived 30,351 unique candidate keys from map draws, including 3,862 exact
matches to the captures. The remaining 26,489 depend on the rectangles and palettes that
Enhanced requests in play. A matching key replaces the texture automatically.

All 200 maps have an editable glTF 2.0 binary (`.glb`) with embedded 1024x1024 RGBA PNGs.
Separate PNGs sit beside each model. Geometry covers the static terrain tops and walls.
Characters, scripts, animated palette cycles and complete scenes are outside these files.
Keep the GLBs outside the game's mods folder. Enhanced reads the ZIP archives (and legacy `.pk4` archives).

Completed captures loaded 199 distinct area IDs including the starting camp. Direct jumps
to area 075 crashed the isolated test session. Its terrain comes from the disc and remains
unverified in gameplay. Shared keys, animation, lighting, cropped tiles and palette changes
mean the archive counts do not measure screen coverage. Unseen glyphs, story variants and
menus may still use the built-in scaler. Enhanced's own settings and localization fonts
are separate from the disc UI.

## Add textures as you play

Run this optional launcher from the ComfyUI Python environment. Pass the folder holding
your existing Faithful packs. The game uses your normal save configuration and starts
with 2x internal resolution, 4x texture scaling and All policy.

```sh
python play_faithful.py "$BINARY" "$DISC" "$COMFYUI" "$UPSCALE_MODELS" "$PACKS" sessions
```

After a clean exit it compares captured keys with every Faithful archive in that folder.
It skips known keys and writes new parts under `sessions/session-*/output/packs/`. Copy
the new ZIPs into the same folder before the next session and enable the desired parts.
Existing packs are left intact. The game limits each capture session to 256 MiB and the
mod catalog to 256 packs. Keep only the groups you need installed. Archive unsorted
captures privately. Each new session starts with a fresh capture budget.

## Rebuild locally

Use a USA disc, a built Enhanced source checkout with its route tools, and the Python
environment of a CUDA-capable ComfyUI installation. Supply the directory containing
`RealESRGAN_x4plus_anime_6B.safetensors`. The tested model's SHA-256 is
`727b0c83e618a9d1b905e7ec32367d7c3e7554bb6506d84ecd85f8d82b5c14dc`.
Current Enhanced includes the texture-only manifest fix. The source kit keeps
`enhanced-loader.patch` for older revisions; apply it and rebuild before testing.

Run from the kit directory with a fresh work path. The Linux runner uses offscreen Vulkan,
isolated memory cards and the checkout's route expansion. It runs the early game repeatedly
to separate cumulative texture dumps. It copies its own camp save for later routes.

```sh
python capture_faithful.py "$ENHANCED" "$ENHANCED/build/linux-x64/bin/bof3-enhanced" \
  "$DISC" "$COMFYUI" "$UPSCALE_MODELS" build/usa
(cd build/usa/output/packs && sha256sum --check SHA256SUMS.txt)
```

### Reproduce the field and map additions

Field sampling needs the isolated camp save produced above. It uses a temporary Luau mod only
inside each capture directory.
The recipe contains the 132 successful routes. Other builds or disc revisions can diverge.
The helper stops if the loaded area set differs. Never install the capture mod for play.

The terrain tools require the extracted USA disc with EMI sidecars and numbered entries,
the local terrain remaster Python sources and the compiled field helper. Set
`TREE` to the extracted disc root containing BIN. Set `REMASTER` to the toolkit directory
and `FIELD` to the helper executable. Run in Bash with fresh output directories.

```bash
mkdir -p build/library
cp build/usa/output/packs/*.zip build/library/
python capture_fields.py "$ENHANCED" "$BINARY" "$DISC" build/usa/save-and-load-93000/saves \
  "$COMFYUI" "$UPSCALE_MODELS" build/library build/fields
cp build/fields/output/packs/*.zip build/library/
python terrain_faithful.py "$TREE" "$REMASTER" "$FIELD" build/terrain
python terrain_export.py "$REMASTER" build/terrain build/maps
groups=()
for dir in build/terrain/terrain-*; do groups+=("$(basename "$dir")=$dir"); done
python faithful.py "$COMFYUI" "$UPSCALE_MODELS" build/tiles --extend build/library "${groups[@]}"
cp build/tiles/packs/*.zip build/library/
python -c 'from faithful import catalog, Path; catalog(Path("build/library"))'
```

The field helper resolves the original quads and UVs. The decoder uses the USA texture
upload at 0x0A081000 and palette block at 0x80033E00. A 32-word by 32-line upload yields
64x32 indexed pixels. The builder also generates 16x16 keys for exact tile rectangles.
For editing, each GLB layer uses 70% bicubic filtering, 30% nearest and nearest coverage.
It keeps the source mesh bytes. The engine packs use the ComfyUI process below.

For additional areas, play with 4x scaling, All policy and `--dump-textures FRESH_DIRECTORY`.
Run the following command using fresh output paths. List the earlier capture directories
first to keep shared keys in their original groups. Each group name uses lowercase letters,
digits and hyphens and starts with a letter.

```sh
python faithful.py "$COMFYUI" "$UPSCALE_MODELS" build/extended \
  title=captures/title map=captures/map desert=captures/desert
```

## Processing and verification

Enhanced hashes decoded RGBA pixels with FNV-1a. The builder checks dimensions and keys,
deduplicates across routes and extends neighboring colors into transparent pixels. ComfyUI
ImageScaleBy mixes nearest and bicubic scaling. The font page uses 30% bicubic and all other
pages use 70%. For non-font images at least 16 pixels on each side, UpscaleModelLoader and
ImageUpscaleWithModel supply detail bounded to 2.5% of each color channel's range. Enhanced
restores the original coverage. No diffusion, redrawing or glyph substitution is used.

The builder splits by sorted texture key at 900 images or 8 MiB of PNG data per part.
ZIP metadata adds a small overhead. Check the game log for enabled IDs and
`Using replacement texture`. Compare the same route at matching VBlanks with and without
packs. Check small letter counters, transparency, tile edges, menu icons and motion.

Keep captures, saves, screenshots and generated packs private. The source kit contains
no disc art or model weights. Public distribution of the generated art requires separate review.
