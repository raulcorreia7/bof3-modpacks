# Spell light and haptics

Triggers a warm dynamic light pulse, ember burst, and short haptic tap on spell casts, controlled by
conditional menu settings (`visible_when` and `enabled_when`).

## Use it

1. Copy this folder into `mods/` and enable **Spell Light and Haptics** under **System -> Mods**.
2. Adjust **Light strength** and **Controller rumble** inside the mod's settings page.
3. Reload live after edits with `Ctrl+F6` (`openbof3`) or `--watch-mods` / `mods reload`
   (`bof3-enhanced`).

Requires `capabilities = ["render.write"]` for mutating lights and particles.
