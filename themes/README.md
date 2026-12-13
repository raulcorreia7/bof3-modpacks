# Overlay themes

Choose a palette for Enhanced's menus and settings. Enhanced RC3 includes these themes. In **Game → Mods**, enable the theme by name.
Enabling another theme replaces the current one. Disable the active theme to restore the usual
overlay.

| Theme            | Pack ID            | Palette and emblem                       |
| ---------------- | ------------------ | ---------------------------------------- |
| Lagoon           | `lagoon`           | Deep teal, mint and a breaking wave      |
| Solstice         | `solstice`         | Walnut, warm amber and a sunrise         |
| Orchid           | `orchid`           | Dark violet, pink and an orchid blossom  |
| Christmas        | `christmas`        | Evergreen, warm white and a pixel tree   |
| 30th Anniversary | `30th-anniversary` | Gold on plum with a pixel crown and “30” |
| Black Lantern    | `black-lantern`    | Blue-black, copper and a glowing lantern |

Use a pack ID for a one-run selection, for example `--mod christmas`. Pair Black Lantern with the
Nightfall expedition or use it on its own.

## Make a palette

Set `style = "modern"` in `theme.toml` and give each color a six-digit RGB integer. For example,
`accent = 0x45F3CC` gives Lagoon its mint highlight. Check that primary text remains readable
against both the active card and the darker panels.

Each theme stores an indexed 16×16 emblem in `assets/ui/emblem.txt` in the PK4. In the source tree,
the pixel files live under `assets/ui/`. Read and write the 256 digits in row order, from left to
right and top to bottom. In the packaged file, omit the trailing newline.

| Digit | Color        |
| ----- | ------------ |
| `0`   | Transparent  |
| `1`   | Accent       |
| `2`   | Primary text |
| `3`   | Danger text  |

Add `emblem = "assets/ui/emblem.txt"` to `mod.toml` when including an emblem file. Enhanced looks
for the asset inside that pack. The official build keeps the palette and the image in separate
files.

Edit the palette values in `scripts/main.luau` to generate a TOML file. Run this from the `themes`
source directory or an extracted theme pack with Luau 0.750.

```sh
luau scripts/main.luau -a orchid > my-theme.toml
```

The generator also accepts a 256-digit emblem as a second argument for an inline theme. Use the
separate asset path above to package an emblem alongside the palette.
