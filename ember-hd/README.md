# Ember HD

On Enhanced desktop RC1, copy a PK4 into `mods/` and open Game → Mods. Select
`ember-hd` for Light, `ember-sharp` for HD, `ember-aurora` for palette glow,
`ember-prism` for CAS or `ember-comfort` for HD with flash reduction. Switching
profiles restores your previous values. The selectable Comfort pack changes only video.

For a direct launch, the Light archive also includes all five full configuration files.
Use your own US game disc image. Start directly from
the downloaded PK4. Replace the paths with yours. On Windows use `bof3-enhanced.exe`.

```sh
./bof3-enhanced --pack "/path/to/bof3-ember-hd.pk4" --config pack:hd.toml "/path/to/game.cue"
```

Change `pack:hd.toml` to any profile below. The profile supplies the settings for this session,
starting with the default controls. The PK4 is read-only. Menu changes last until you quit.
Profiles share the normal Enhanced save storage. Omit both flags to return to your own settings.

## Choose a profile

- **`pack:hd.toml`** renders at 4× with 16:9 geometry, 2× xBRZ texture scaling, sharp bilinear
  polygon filtering, SMAA, 24-bit color, debanding and smoother movie chroma. Selective Glow
  adds a soft halo around bright pixels.
- **`pack:light.toml`** keeps the original camera width and uses 2× rendering, 2× MMPX texture
  scaling and sharp bilinear output. It skips post-process anti-aliasing and glow. Start here
  on a slower GPU or when a wide camera reveals gaps beyond the map.
- **`pack:comfort.toml`** adds flash reduction, rewind (F4), pause and mute on focus loss, and
  muted 3× fast-forward to HD. Rewind uses extra memory. Hold G or press and hold the right stick,
  highlight Fast-Forward at the top, then use Q/E or the shoulder buttons to adjust speed.
  Release to toggle fast-forward. Save moves to the bottom.
- **`pack:aurora.toml`** uses HD with lavender and gold highlights. The glow follows matching
  colors across the screen, including movies. Two objects of the same color can both glow.
- **`pack:prism.toml`** pairs HD rendering and SMAA with contrast-adaptive sharpening (CAS)
  and Cool Shadows. It sharpens fine detail and cools dark colors more strongly near the corners.
  Bright areas keep their original color. Choose Prism for a crisper image without glow.

These effects work on the existing artwork. The pack contains no game data, replacement meshes,
texture artwork or per-object light masks. To keep HD effects with the original camera width,
append `--set video.widescreen=off` to the launch command.

## Keep your changes

Open the PK4 as a ZIP and copy one TOML file to a writable folder. Launch with the file path so
Enhanced can save menu changes there.

```sh
./bof3-enhanced --config "/path/to/my-ember.toml" "/path/to/game.cue"
```

To customize Aurora, edit `colors = [0xC073FF, 0xFFE593]` under `[glow]`. Use one to four
`0xRRGGBB` values. Leave `display_effect = "selective_glow"` under `[video]`. Remove the colors
line to return to brightness-based glow.

## Generate a profile

The included strict Luau script runs outside the game. Players can use all five profiles without
installing Luau. With Luau 0.750, run these commands from the extracted pack folder to generate
a Comfort profile or a custom Aurora profile with turquoise and amber highlights.

```sh
luau scripts/main.luau -a comfort > my-comfort.toml
luau scripts/main.luau -a aurora 30D5C8 FFBF00 > my-aurora.toml
```

The first argument is `hd`, `light`, `comfort`, `prism` or `aurora`. Only Aurora accepts extra
arguments. Use up to four six-digit hex colors without a prefix. Omit them to keep lavender and gold.
