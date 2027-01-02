# Custom HUD widget

Creates a custom settings page, draws a safe-zone battle counter overlay, posts a toast when battle
starts, and saves the counter across restarts in `mod.storage`.

## Use it

1. Copy this folder into `mods/` and enable **Custom HUD Widget** under **System -> Mods**.
2. Open the mod's **Battle Counter** page to toggle the HUD or reset the saved count.
3. Reload live with `--watch-mods` or `mods reload` (`bof3-enhanced`); `mod.storage` persists across
   reloads.
