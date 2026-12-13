# Overlay themes

Choose a palette for Enhanced's menus and settings. All six themes ship in the single
`themes.pk4` bundle next to the executable (in `mods/`); they are entries in that bundle,
not separate downloads. In **Game → Mods**, enable the theme by name.
Enabling another theme replaces the current one. Disable the active theme to restore the usual
overlay.

| Theme            | Entry ID           | Palette and emblem                       |
| ---------------- | ------------------ | ---------------------------------------- |
| Lagoon           | `lagoon`           | Deep teal, mint and a breaking wave      |
| Solstice         | `solstice`         | Walnut, warm amber and a sunrise         |
| Orchid           | `orchid`           | Dark violet, pink and an orchid blossom  |
| Christmas        | `christmas`        | Evergreen, warm white and a pixel tree   |
| 30th Anniversary | `30th-anniversary` | Gold on plum with a pixel crown and “30” |
| Black Lantern    | `black-lantern`    | Blue-black, copper and a glowing lantern |

Use an entry ID for a one-run selection, for example `--mod christmas`. Pair Black Lantern
with Nightfall or use it on its own. Saved theme choices from the former per-theme packs
keep working: the entry IDs are unchanged.

## Make a palette

Set `style = "modern"` in the theme TOML and give each color a six-digit RGB integer. For example,
`accent = 0x45F3CC` gives Lagoon its mint highlight. Check that primary text remains readable
against both the active card and the darker panels.

Each theme stores an indexed 16×16 emblem as 256 pixels in `assets/ui/<id>.txt` alongside
its palette in the source tree. Read and write the 256 digits in row order, from left to
right and top to bottom. In the packaged bundle the emblem file omits the trailing newline.

| Digit | Color        |
| ----- | ------------ |
| `0`   | Transparent  |
| `1`   | Accent       |
| `2`   | Primary text |
| `3`   | Danger text  |

For a third-party theme pack, point `theme = "theme.toml"` at the palette in `mod.toml` and
add `emblem = "assets/ui/emblem.txt"` when including an emblem file. Enhanced looks for
the asset inside that pack.

Edit the palette values in `scripts/main.luau` to generate a TOML file. Run this from the
`themes` source directory with Luau 0.750.

```sh
luau scripts/main.luau -a orchid > my-theme.toml
```

The generator also accepts a 256-digit emblem as a second argument for an inline theme.

## License

MIT, copyright (c) 2026 Raúl Correia and BOF3 contributors; the full text is `LICENSE` in the
bof3-modpacks source.
