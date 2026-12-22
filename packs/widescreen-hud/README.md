# Widescreen UI & HUD

Original `schema = 1` widescreen UI and HUD asset pack for Breath of Fire III Enhanced, enabled by
default (`default_enabled = true`). Zero copyrighted retail data, textures, or rips are included.

## Contents

- `mod.toml`: Pack manifest (`schema = 1`, `category = "ui"`, `default_enabled = true`).
- `hud_layout.toml`: Continuous Hor+ anchor rules plus explicit profiles for `16:10`, `16:9`,
  `18:9`, `21:9`, and `32:9` covering Battle HUD (party HP/AP/EX, turn bar, command ring),
  Field/Exploration HUD (readable-width `ui_dialog`, area banner, desert compass, info panel),
  Menu/Camp/Title/Save screens, and notch or ultrawide safe zones.
- `theme.toml`: Cohesive azure, gold, and brass overlay palette paired with the 9-slice UI skins.
- `assets/ui/`: Deterministically generated original 9-slice RGBA PNG skins built by
  `tools/generate_widescreen_hud.py`:
  - `panel_9slice.png`: 64x64 sapphire panel with double gold bevel and brass corner rivets.
  - `dialog_frame_9slice.png`: 96x96 ornate dialog window frame with azure filigree inlay.
  - `gauge_bar_9slice.png`: 48x16 recessed brass-rimmed trough for HP/AP/EX bars.
  - `cursor_accent.png`: 32x32 faceted gold and ivory pointer cursor.
  - `safe_vignette.png`: 128x64 subtle ultrawide peripheral vignette keeping the center clear.

## Rebuilding or customizing skins

Generate standalone PNGs (and an optional `.pk4` archive) using pure Python stdlib:

```sh
python3 tools/generate_widescreen_hud.py build/widescreen-hud
python3 tools/generate_widescreen_hud.py build/widescreen-hud --pack build/packs/widescreen-hud.pk4
```

The standard `make build` and `make check` targets regenerate these skins automatically inside
`widescreen-hud.pk4` and verify byte-identical dual builds.
