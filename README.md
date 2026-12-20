# Breath of Fire III Enhanced pack sources

Source for the optional Enhanced packs: 13 menu language catalogs, nine Mod API
v1 Luau script packs, the Remaster kit, and the 4× texture pack builder. `build.py` produces
`languages.pk4` and the nine script `.pk4` packs; `--remaster` also builds
`remaster.zip`. Official Enhanced desktop archives do not bundle the language pack; packs are
distributed through the [Mod Packs release](https://github.com/raulcorreia7/bof3-mods/releases).
Modders and developers build them here.

**No game data is included.** Bring your own USA disc. This is a fan project, not affiliated with
or endorsed by Capcom. *Breath of Fire* is a Capcom trademark.

[Enhanced desktop releases](https://github.com/raulcorreia7/bof3-downloads/releases) ·
[Mod Packs releases](https://github.com/raulcorreia7/bof3-mods/releases) ·
[Changelog](CHANGELOG.md)

[HD Studio](docs/studio.md) covers the editor, five 4× editions, optional gameplay mods and the verification pipeline.

## Packs

| Source                                    | What it holds                                                                                                                                                |
| ----------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| [Overlay languages](locales/README.md)    | 13 catalogs in Gameplay → Language, with regional fonts where needed                                                                                         |
| Mod API v1 script packs (`packs/`)        | Nine Luau v1 packs: Battle Chain, Elite Affixes, Field Triage, Haptic Feedback, Master Guard, Second Wind, Seeded Remix, Shared Training, Tactical Hard Mode |
| Remaster kit (`remaster/`, `remaster.py`) | `remaster.zip` with the Remaster profile, light profile and offline generator for a private font page                                                        |
| [Faithful base 4×](docs/faithful.md)      | 122 independently selectable USA texture packs, an optional 4× preset, capture and terrain tools, and editable map exports                                  |
| Texture pack builder (`texture_pack.py`)  | Tooling to turn custom `--dump-textures` captures and upscaled PNGs into selectable texture `.pk4` packs                                                    |

The language catalogs cover the older 397-string menu catalog; new 0.6 settings may fall back to
English. [Play with the optional Remaster](docs/remaster.md) for 2× graphics, clearer text and
playback filters. Build the kit with `python3 build.py dist --remaster`.

## Build

Python 3.11 or newer builds the bundles and script packs and runs the checks:

```sh
python3 build.py dist
python3 test_packs.py dist
python3 test_locales.py
python3 test_remaster.py
python3 test_texture_pack.py
python3 -m unittest test_faithful
```

[Build and verify the packs](docs/building.md) explains each check.

## 4x texture packs

[Faithful pack guide](docs/faithful.md) covers independent ComfyUI packs and the optional 4× preset.

`texture_pack.py` prepares and packs selectable Enhanced texture mods. Capture the original
textures with `bof3-enhanced --dump-textures DIR --set video.texture_scale=4x --set
video.texture_policy=all` (those `video.*` names are Enhanced's CLI setting IDs), then:

```sh
python3 texture_pack.py prepare CAPTURES INPUTS
# Upscale inputs to 4x PNGs (e.g. ComfyUI ImageScaleBy, upscale_method=bicubic, scale_by=4.0).
python3 texture_pack.py build CAPTURES UPSCALED out/ui-fonts-upscale.pk4 \
  --selection INPUTS/selection.json
```

The built pack declares `textures = true` and writes a `profile.toml` in the canonical
`schema_version = 2` nested format: 4x texture scaling for all textures, nearest texture
filtering, bicubic output, precise geometry, debanding, 24-bit color and chroma smoothing. Copy
it to the game's `mods/` folder and toggle it under Gameplay → Mods.

## License

MIT; see [LICENSE](LICENSE). Language packs with extra glyphs carry their font licenses
(SIL Open Font License) in `assets/FONT-LICENSE.txt`.
