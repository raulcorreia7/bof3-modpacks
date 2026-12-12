# Ember HD

Use a build of Enhanced with **Ember Glow** in Display → Screen Filters. Keep the pack in a separate
folder. Open the PK4 as a ZIP and extract it once. Rename a copy to `.zip` if your archive manager
needs it. Make a writable copy of the profile you want. Enhanced can save menu changes to that copy.

```sh
./bof3-enhanced --config "/path/to/my-ember.toml" "/path/to/game.cue"
```

On Windows use `bof3-enhanced.exe`. Start normally without `--config` to return to your own
settings. These profiles start with the game's default controls. They use the same save storage as
your other Enhanced sessions.

| Copy this file | What changes                                                                                                                                                                                                                      |
| -------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `hd.toml`      | 4× rendering, 2× xBRZ textures, 16:9 geometry, sharper polygon sampling, smoother lighting and movie chroma, SMAA and a soft glow around highlights.                                                                              |
| `light.toml`   | 2× rendering, 2× MMPX textures, original frame width, no glow or post AA. Try this first on a slower GPU or when a camera reveals gaps.                                                                                           |
| `comfort.toml` | HD plus softer flashes, rewind, pause and mute on focus loss, and muted 3× fast-forward. Hold G or the right stick, select the top command, use Q/E or the shoulders for speed, then release to toggle. Save moves to the bottom. |

For lavender and gold highlights, choose `aurora.toml`. This profile includes the HD settings
and adds `colors = [0xC073FF, 0xFFE593]` under `[ember]`. Use one to four RGB colors to customize
it. Matching colors anywhere on screen can glow, including in movies. Remove the colors line to
restore the standard brightness effect.

The standard effect uses screen brightness. It preserves artwork and game timing. The pack includes no game
data, replacement meshes or authored texture masks. Some wide cameras reveal the end of the map. Set
Widescreen to Off to restore the original framing.

## Customize

The included strict Luau script runs when building profiles. Players only need Enhanced. With Luau
0.750 installed, edit the script and regenerate a profile in a new file.

```sh
luau scripts/main.luau -a comfort > custom.toml
```
