# Ember HD

Choose a display profile for your screen and GPU. Enhanced RC3 includes these profiles. Open **Game → Mods** and enable the profile by name.

| Profile | Pack ID         | Picture                                                                                    |
| ------- | --------------- | ------------------------------------------------------------------------------------------ |
| Light   | `ember-hd`      | 2× rendering, 2× MMPX textures and sharp bilinear output. Keeps the original camera width. |
| HD      | `ember-sharp`   | 4× rendering, automatic widescreen, 2× xBRZ sprites and scenery, MSAA 2× and Selective Glow.         |
| Comfort | `ember-comfort` | HD rendering with flash reduction and motion smoothing off.                                                         |
| Aurora  | `ember-aurora`  | HD rendering with a violet and gold Selective Glow palette.                                |
| Prism   | `ember-prism`   | 4× rendering with contrast-adaptive sharpening, SMAA and Cool Shadows.                     |

HD, Aurora and Prism smooth supported field camera motion. You can turn it off under
**Display → Screen Filters**. Prism leaves sprites at native texel detail. HD, Comfort and Aurora
scale the original artwork from your own disc at runtime. These are display profiles and include
no replacement models or disc textures.

Start with Light on a slower GPU or when wide geometry reveals gaps outside a map. Selective Glow
follows matching colors across the screen, including movies. On upscaled textures, HD and Aurora
also preserve the brightness of matching source colors under dim lighting. The effect depends on
the palette in each scene. Disabling a profile restores your
previous settings and preserves manual changes you made while it was enabled.

## Use a standalone configuration

`bof3-ember-hd.pk4` also contains the five complete TOML configurations. Use a direct
launch to try one. Replace the paths with yours.

```sh
./bof3-enhanced --pack "/path/to/bof3-ember-hd.pk4" --config pack:hd.toml "/path/to/game.cue"
```

Choose `pack:light.toml`, `pack:comfort.toml`, `pack:aurora.toml`, or `pack:prism.toml` to switch
it. The full Comfort configuration includes rewind, pause and mute on focus loss, and muted 3×
fast-forward. The selectable Comfort pack applies its video settings only. Packed configurations
last for the session. Extract a TOML file and pass its filesystem path to `--config` if you want
menu changes written back.

## Generate a profile

The included strict Luau generator runs outside the game. With Luau 0.750, run the following from an
extracted Ember pack or the `ember-hd` source directory.

```sh
luau scripts/main.luau -a comfort > my-comfort.toml
luau scripts/main.luau -a aurora 30D5C8 FFBF00 > my-aurora.toml
```

Aurora accepts one to four six-digit RGB values with no prefix. Run it with no colors to use the
violet and gold defaults. The effects process artwork from your own disc at runtime.
