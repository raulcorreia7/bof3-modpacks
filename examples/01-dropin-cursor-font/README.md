# Drop-in cursor and font

Zero-code template replacing the menu hand cursor with a 2x (48 x 24) clean-room PNG.

## Use it

1. Copy this folder into `mods/` (or zip its contents with `mod.toml` at the archive root).
2. Replace `ui/cursor_hand.png` with your own 1x (24 x 12), 2x (48 x 24), or 4x (96 x 48) PNG,
   WebP, or uncompressed KTX2 image.
3. Optionally add `fonts/ui.ttf` (and `fonts/ui_bold.ttf`; `.otf` also works) to swap the UI font.
4. Enable **Drop-in Cursor and Font** under **System -> Mods** (or pass `--mods-dir ./mods --mod
   dropin-cursor-font`).

Edit files and press `Ctrl+F6` in `openbof3` (or run `mods reload` in `bof3-enhanced`) to inspect
updates live.
