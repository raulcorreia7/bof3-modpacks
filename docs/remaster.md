# Remaster for Enhanced

Use an Enhanced desktop build that supports `schema_version = 1` display profiles, Sound
Character and `--asset-pack`. You need your own US disc. Extract `remaster.zip` first.

## Play with the picture and sound profile

Copy `mods/remaster.pk4` into the game's `mods` folder. Restart and turn on **Remaster** in
**Gameplay → Mods** (named **Game → Mods** in older language packs). Turn it off there to
restore your previous settings. No Python is needed.

- The 2× profile renders at 2× with precise geometry and 2× texture scaling for all textures
  using nearest filtering, sharp bilinear output, 24-bit color, debanding and movie chroma
  smoothing. It keeps the original meshes and animations. Debanding smooths gradients and chroma
  smoothing reduces color blocks in movies.
- The profiles set Sound Character to Clear, bringing out detail in quieter sounds. Try Warm or
  Off under **Sound → Sound Character**. The original music, samples and loops stay intact.

## Optional brighter lettering and 1× mode

Use Python 3.11 or newer. Run these commands from the unpacked folder. If you have an extracted US
disc, skip the first command. Otherwise use the `bof3` command from bof3-tools to extract it.

```sh
bof3 disc extract -i "Breath of Fire III (USA).cue" -o "$HOME/bof3-disc"
python3 remaster.py "$HOME/bof3-disc" "$HOME/bof3-remaster"
bof3-enhanced "Breath of Fire III (USA).cue" --mods-dir "$HOME/bof3-remaster/mods" --mod remaster --asset-pack "$HOME/bof3-remaster/private-font.pk4"
```

Choose a new private output folder outside any repository. The generator writes a profile in
`mods/` and a private copy of the font page in `private-font.pk4`. It brightens middle ink shades
in dialogue, small text, interface letters and battle digits with the original palette. Your disc
stays untouched. **Do not share the private font pack.**

For slower hardware, add `--light` to the Python command to use the 1× profile: texture scaling
and debanding are off, while sharp bilinear output, precise geometry, 24-bit color and Clear
sound character remain. Use only one copy of the profile at a time. The extracted disc folder
also works in place of the CUE at launch. Omit `--asset-pack` and its filename to restore the
original lettering. Keep the same font pack when replaying recorded input.
