# Modern overlay themes

Choose a palette for the Enhanced overlay.

- **Lagoon** uses deep ocean blues, mint highlights and coral warnings.
- **Solstice** pairs warm walnut panels with amber highlights and ivory text.
- **Orchid** sets bright pink highlights and peach warnings against violet panels.
- **Christmas** pairs evergreen panels and warm white text with a snowy pixel tree.
- **30th Anniversary** uses gold highlights and deep plum panels with a pixel crown and “30”.

## Use a theme

Place the theme's PK4 in the `mods` folder beside the Enhanced executable. Select the theme
in the Mods menu, or pass its ID with `--mod`. The available IDs are `lagoon`, `solstice`,
`orchid`, `christmas` and `30th-anniversary`. On Windows use `bof3-enhanced.exe`.

```sh
./bof3-enhanced --mod christmas "/path/to/game.cue"
```

Use `--mods-dir DIR` to load packs from another folder. Disable the theme in the Mods menu to
restore your usual overlay.

The two celebration packs store their indexed textures at `assets/ui/emblem.txt` inside the PK4.
The pack's own manifest names the texture. Editing another archive cannot replace it.

## Make your own palette

Each color is a six-digit RGB integer. For example, `accent = 0x45F3CC` gives Lagoon its mint
highlight. Check your text against the active card as well as the darker panels. Keep warnings
visually distinct from the accent.

The optional `emblem` is a string of 256 digits for a 16×16 pixel image, ordered from left to
right and top to bottom. Use `0` for transparent pixels, `1` for `accent`, `2` for
`text_primary` and `3` for `danger`.

You can also edit the palettes in `scripts/main.luau` and generate a new file from the extracted
folder with Luau 0.750. The generator runs outside the game.

```sh
luau scripts/main.luau -a orchid > my-theme.toml
```
