# Widescreen UI & HUD

**Category:** `ui` · **Tags:** `ui`, `hud`, `layout` · **Conflicts:** none · **Preview:** [Mods Manager & Live Preview UI](https://raulcorreia7.github.io/bof3-previews/?view=tracks&track=mods-ui)

Original `schema = 1` widescreen UI and HUD asset pack for Breath of Fire III Enhanced, enabled by
default (`default_enabled = true`). Zero copyrighted retail data, textures, or rips are included.

## Contents

- `mod.toml`: Pack manifest (`schema = 1`, `category = "ui"`, `default_enabled = true`).
- `hud_layout.toml`: `WidescreenHUDLayout` (`schema = 1`) profiles for `4:3`, `16:10`, `16:9`,
  `18:9`, `21:9`, and `32:9` defining safe insets, battle anchor margins, dialog width and bottom
  margin, and menu, title, and save frame widths.
- `theme.toml`: Azure Brass Classic `schema = 1` theme palette using integer `0xRRGGBB` colors,
  design tokens, semantic tones, and 9-slice sprite bindings matching `bof3-enhanced`.
- `assets/ui/`: Deterministically generated original 9-slice RGBA PNG skins built by
  `tools/generate_widescreen_hud.py`:
  - `panel_9slice.png`: 256x256 (4x HiDPI) sapphire panel with smooth rounded bevel and shaded brass corner rivets.
  - `dialog_frame_9slice.png`: 384x384 (4x HiDPI) ornate dialog window frame with azure filigree and faceted diamond inlays.
  - `gauge_bar_9slice.png`: 192x64 (4x HiDPI) recessed brass-rimmed trough for HP/AP/EX bars.
  - `cursor_accent.png`: 128x128 (4x HiDPI) faceted gold and ivory pointer cursor with smooth outline.
  - `safe_vignette.png`: 512x256 (4x HiDPI) subtle banding-free ultrawide peripheral vignette keeping the center clear.

## Rebuilding or customizing skins

Generate standalone PNGs (and an optional `.zip` archive) using pure Python stdlib:

```sh
python3 tools/generate_widescreen_hud.py build/widescreen-hud
python3 tools/generate_widescreen_hud.py build/widescreen-hud --pack build/packs/widescreen-hud.zip
```

The standard `make build` and `make check` targets regenerate these skins automatically inside
`widescreen-hud.zip` and verify byte-identical dual builds.
