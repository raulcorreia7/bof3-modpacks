# Artist workflow

Turn raw *Breath of Fire III* disc textures into a shareable `.zip` pack with companion PBR maps
and lighting rules. No programming is required.

Never commit or redistribute retail disc data, extracted textures, or 60fps opening videos. Share
only original artwork, presets, and generated manifests.

## 1. Prepare source textures

Use [BOF3 Studio](https://github.com/raulcorreia7/bof3-studio) to inspect data or follow the
[capture guide](../README.md#make-a-4x-texture-pack). Run
`python3 texture_pack.py prepare CAPTURES INPUTS` to create PNGs and a selection manifest.

## 2. Paint or upscale PNGs

Edit PNGs in Aseprite, Krita, GIMP, or Photoshop, or upscale with ComfyUI or chaiNNer. Keep
original filenames or add material hints (`stone`, `wood`, `metal`, `water`, `foliage`, `crystal`,
`lantern`) so automatic classification picks matching defaults.

## 3. Generate companion PBR maps and a pack

Place sRGB albedo PNGs in class folders under `my-textures/`, one frame or tile per input. The tool
skips companion folders and suffixes such as `_n`, `_orm`, and `_e`.

| Folder     | Lighting                                        | Tangent basis | Casts shadows |
| ---------- | ----------------------------------------------- | ------------- | ------------- |
| `lights/`  | Emitter                                         | Quad          | No            |
| `sprites/` | Actor with alpha coverage                       | Billboard     | Yes           |
| `effects/` | Emissive                                        | Quad          | No            |
| `terrain/` | Ground                                          | UV            | Yes           |
| `models/`  | Raised surface                                  | Mesh          | Yes           |
| `ui/`      | Unlit, flat normals, neutral ORM, zero emission | None          | No            |

Pass `--asset-class sprites` for a single folder of actor frames. Keep captured
`WIDTHxHEIGHT-0123456789abcdef.png` or `tex-WIDTHxHEIGHT-0123456789abcdef.png` names at exact 4x
native dimensions so Enhanced binds the replacement at runtime.

```sh
python3 tools/modernize_assets.py my-textures build/modern-pbr --pack build/my-modern-pbr.zip
python3 tools/modernize_assets.py my-textures build/modern-pbr --pack build/my-modern-pbr.zip --check
```

The `--check` pass recomputes every file without writing and checks manifests, pixels, archive
members, and unexpected PNGs under `media/`.

- `pack.toml`: sources, dimensions, decoded RGBA hashes, and file paths.
- `materials.toml`: sRGB albedo, UV set, lighting, shadow policy, and normal strength.
- Bound maps share the filename under `media/render/`, `media/normals/`, and `media/orm/`; sprites
  add grayscale `media/coverage/` masks.
- Normals are linear tangent-space (OpenGL +Y up); ORM packs occlusion, roughness, and metallic.
  Bound emissive masks put peak intensity in red.

Generate standalone brightmaps (`_e.png` or `_brightmap.png`) against
[`packs/brightmaps/`](../packs/brightmaps/README.md):

```sh
make brightmaps INPUT=my-textures OUT=build/brightmaps
python3 tools/generate_brightmaps.py my-textures build/brightmaps --suffix _e --preview --pack mods/my-brightmaps.zip
python3 tools/generate_brightmaps.py my-textures build/brightmaps --all-categories --pack mods/brightmaps-all.zip
```

`--all-categories` writes `_e.png`, `_n.png`, `_orm.png`, and `brightmaps-report.json`. Generate
widescreen HUD 9-slice skins from [`packs/widescreen-hud/`](../packs/widescreen-hud/README.md):

```sh
python3 tools/generate_widescreen_hud.py build/widescreen-hud --pack mods/widescreen-hud.zip
```

Both `brightmaps` and `widescreen-hud` default to `default_enabled = true`.

## 4. Area atmosphere presets

Seven area presets ship inside Enhanced (`dauna-mine`, `cedar-woods`, `rhapala`, `desert`,
`volcano`, `caer-xhan`, `camp-night`). [`packs/brightmaps/mapping.toml`](../packs/brightmaps/mapping.toml)
links brightmaps, reflections, and weather profiles to those preset IDs.

## 5. Preview live in Enhanced

Copy the checked ZIP into `mods/` and run:

```sh
bof3-enhanced "Breath of Fire III (USA).cue" \
  --dev-mode --mods-dir ./mods --mod modern-pbr
```

Open the Dev Room workbench and switch to **Visual Lab** to inspect lighting, normals, brightmaps,
shadows, and aspect ratios.

## 6. Package a local 60fps opening movie

Never bundle video binaries in releases or Git. Package your own opening video locally:

```sh
make opening-60fps INPUT=/path/to/opening.mpg TIER=1080
```

Non-MPEG-1 inputs transcode via `ffmpeg` into `build/opening-60fps.zip`.

## 7. Share your `.zip`

Confirm the archive holds only original artwork and TOML manifests before publishing. See
[hosting-a-catalog.md](hosting-a-catalog.md) for `catalog.py` usage.
