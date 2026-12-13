# Ember HD

Choose a display profile for your screen and GPU. Open **Game → Mods** and enable the profile by name.

| Profile | Pack ID         | Picture                                                                                    |
| ------- | --------------- | ------------------------------------------------------------------------------------------ |
| Light   | `ember-hd`      | 2× rendering, 2× MMPX textures and sharp bilinear output. Keeps the original camera width. |
| HD      | `ember-sharp`   | 4× rendering, automatic widescreen, 2× xBRZ sprites and scenery, MSAA 2× and Selective Glow.         |
| Prism   | `ember-prism`   | 4× rendering with contrast-adaptive sharpening, SMAA and Cool Shadows.                     |

HD and Prism smooth supported field camera motion. You can turn it off under
**Display → Screen Filters**. Prism leaves sprites at native texel detail. HD scales the
original artwork from your own disc at runtime. These are display profiles and include
no replacement models or disc textures.

Start with Light on a slower GPU or when wide geometry reveals gaps outside a map. Selective Glow
follows matching colors across the screen, including movies. On upscaled textures, HD
also preserves the brightness of matching source colors under dim lighting. The effect
depends on the palette in each scene. Disabling a profile restores your
previous settings and preserves manual changes you made while it was enabled.

## Use a standalone configuration

`bof3-ember-hd.pk4` also contains the three complete TOML configurations. Use a direct
launch to try one. Replace the paths with yours.

```sh
./bof3-enhanced --pack "/path/to/bof3-ember-hd.pk4" --config pack:hd.toml "/path/to/game.cue"
```

Choose `pack:light.toml` or `pack:prism.toml` to switch it. Packed configurations last
for the session. Extract a TOML file and pass its filesystem path to `--config` if you
want menu changes written back.

## Generate a profile

The included strict Luau generator runs outside the game. With Luau 0.750, run the following from an
extracted Ember pack or the `ember-hd` source directory.

```sh
luau scripts/main.luau -a hd > my-hd.toml
luau scripts/main.luau -a light > my-light.toml
luau scripts/main.luau -a prism > my-prism.toml
```

The effects process artwork from your own disc at runtime.

## License

MIT, copyright (c) 2026 Raúl Correia and BOF3 contributors; the full text is `LICENSE` in the
bof3-modpacks source.
