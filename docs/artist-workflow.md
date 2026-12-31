# Artist workflow

This guide walks artists from raw *Breath of Fire III* disc textures to a shareable `.pk4` pack with
companion PBR maps and area atmosphere presets. No programming is required.

Never commit or redistribute retail disc data, extracted textures, or 60fps opening videos. Share
only original artwork, preset files, and generated manifests.

## 1. Extract your disc and open BOF3 Studio

Extract your own US disc (`SLUS-00422`) and launch **BOF3 Studio (`bof3-edit`)** from
[`bof3-tools`](https://github.com/raulcorreia7/bof3-tools):

```sh
bof3 disc extract -i "Breath of Fire III (USA).cue" -o build/disc
bof3-edit export build/disc my-workspace
bof3-edit serve --disc build/disc --workspace my-workspace --open
```

The browser studio runs without a GPU or Vulkan. Use `bof3-edit gui build/disc my-workspace` only
if you built with `--features gpui`.

## 2. Paint or upscale exported PNGs

Edit exported PNGs in your image editor (Aseprite, Krita, GIMP, Photoshop), or generate batch
upscale and PBR templates for ComfyUI or chaiNNer:

```sh
bof3-edit workflow comfyui upscale input.png 4x-AnimeSharp.pth
bof3-edit workflow chainner pbr_maps assets/ model.pth
```

Keep original filenames or add material hints (`stone`, `wood`, `metal`, `water`, `foliage`,
`crystal`, `lantern`) so automatic material classification picks matching defaults.

## 3. Generate companion PBR maps and a pack

Put sRGB albedo PNGs in class folders under `my-textures/`. Use one frame or isolated
tile per input to avoid gradients crossing atlas seams. Keep a separate copy of authored
maps. The tool skips companion folders and suffixes such as `_n`, `_orm` and `_e`.

| Folder | Lighting | Tangent basis | Casts shadows |
| --- | --- | --- | --- |
| `lights/` | Emitter | Quad | No |
| `sprites/` | Actor with alpha coverage | Billboard | Yes |
| `effects/` | Emissive | Quad | No |
| `terrain/` | Ground | UV | Yes |
| `models/` | Raised surface | Mesh | Yes |
| `ui/` | Unlit with flat normals, neutral ORM and zero emission | None | No |

Use `--asset-class sprites` for a single folder of actor frames. Without an override the tool
recognizes UI names first, then class folders and filename hints, with terrain as the fallback.
For Enhanced, keep the captured `WIDTHxHEIGHT-0123456789abcdef.png` or
`tex-WIDTHxHEIGHT-0123456789abcdef.png` name and supply exactly 4× the native dimensions.
A renamed painting gets a content key for offline review and cannot replace a draw on its own.

```sh
python3 tools/modernize_assets.py my-textures build/modern-pbr --pack build/my-modern-pbr.zip
python3 tools/modernize_assets.py my-textures build/modern-pbr --pack build/my-modern-pbr.zip --check
```

The second command recomputes every file without writing. It checks both manifests, pixels,
archive members and unexpected PNGs under `media/`. Repeat any custom options such as
`--normal-strength 0.75`. Counts refer to unique sets per class. Identical pixels with different
draw keys or material rules stay separate. Use a fresh output folder outside the input tree.

- `pack.toml` records sources, dimensions, decoded RGBA hashes and file paths.
- `materials.toml` records the sRGB albedo, UV set, lighting, shadow policy and bake strength.
  These are authoring notes. Enhanced uses draw keys and separate `media/materials/render.toml`
  overrides for runtime lighting.
- Bound keys use the same filename under `media/render/`, `media/normals/` and `media/orm/`.
  Sprite alpha also supplies a grayscale `media/coverage/` mask. Unbound normals and ORM
  use the offline `_n.png` and `_orm.png` suffixes.
- Read normals as linear tangent vectors (OpenGL +Y up) and linear ORM as red occlusion,
  green roughness and blue metallic. The linear `media/emissive/<key>_e.png` records RGB
  for offline art. Bound masks put peak intensity in red, the channel Enhanced samples.

For standalone companion brightmaps (`_e.png` or `_brightmap.png`) with spectral gating, flat-white
UI/text protection, and an optional side-by-side contact sheet, run `tools/generate_brightmaps.py`
against the declarative `schema = 1` rules in [`packs/brightmaps/`](../packs/brightmaps/README.md):

```sh
make brightmaps INPUT=my-textures OUT=build/brightmaps
python3 tools/generate_brightmaps.py my-textures build/brightmaps --suffix _e --preview --pack mods/my-brightmaps.pk4
python3 tools/generate_brightmaps.py my-textures build/brightmaps --all-categories --pack mods/brightmaps-all.pk4
```

Passing `--all-categories` outputs companion `_e.png`, `_n.png`, and `_orm.png` maps plus a
deterministic `brightmaps-report.json` across all 13 rule categories. See
[`packs/brightmaps/mapping.toml`](../packs/brightmaps/mapping.toml) for the full legacy-to-modern
lighting mapping cross-referenced with the built-in area atmosphere presets.

For original widescreen HUD 9-slice skins and `WidescreenHUDLayout` profiles (`4:3` through `32:9`),
edit [`packs/widescreen-hud/`](../packs/widescreen-hud/README.md) or regenerate standalone PNGs with:

```sh
python3 tools/generate_widescreen_hud.py build/widescreen-hud
python3 tools/generate_widescreen_hud.py build/widescreen-hud --pack mods/widescreen-hud.pk4
```

Both `brightmaps` and `widescreen-hud` ship with `default_enabled = true`.

## 4. Area lighting, weather, and particles

The seven area atmosphere presets are built natively into Enhanced, so no separate
`modern-atmosphere` pack is required:

- `dauna-mine`
- `cedar-woods`
- `rhapala`
- `desert`
- `volcano`
- `caer-xhan`
- `camp-night`

[`packs/brightmaps/mapping.toml`](../packs/brightmaps/mapping.toml) cross-references these preset
IDs when pairing brightmaps, reflections, and weather profiles.

## 5. Preview live in Enhanced

Copy the checked ZIP with bound keys into your local `mods/` folder and launch Enhanced.

```sh
bof3-enhanced "Breath of Fire III (USA).cue" \
  --dev-mode --mods-dir ./mods --mod modern-pbr
```

Press `F9` to open the Dev Room workbench and jump to the **Visual Lab** to inspect lighting,
normals, brightmaps, shadows, and aspect ratios.

## 6. Package an optional 60fps opening movie (local only)

Never bundle video binaries in releases or repositories. To package your own opening video locally:

```sh
make opening-60fps INPUT=/path/to/opening.mpg TIER=1080
```

Non-MPEG-1 inputs (`.mp4`, `.mkv`, `.webm`) are transcoded to a temporary 60fps MPEG-1 stream when
`ffmpeg` is installed, then packed into `build/opening-60fps.pk4`.

## 7. Share your `.pk4`

Verify your `.pk4` contains only original artist assets and TOML manifests before sharing or
publishing it in a catalog. See [Hosting a catalog](hosting-a-catalog.md) for `catalog.py`
examples.
