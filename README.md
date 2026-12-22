# Breath of Fire III Enhanced packs and Studio

**BOF3 projects:**
[Decompilation](https://github.com/raulcorreia7/bof3-decomp) ·
[Classic](https://github.com/raulcorreia7/bof3-classic) ·
[Enhanced](https://github.com/raulcorreia7/bof3-enhanced) ·
[Downloads](https://github.com/raulcorreia7/bof3-downloads) ·
[Tools](https://github.com/raulcorreia7/bof3-tools) ·
[Player](https://github.com/raulcorreia7/bof3-player) ·
[Mod packs](https://github.com/raulcorreia7/bof3-modpacks) ·
[Mod releases](https://github.com/raulcorreia7/bof3-mods) ·
[Wiki](https://github.com/raulcorreia7/bof3-wiki) ·
[Status](https://github.com/raulcorreia7/bof3-status)

[BOF3 Studio](docs/studio.md) is a Rust editor for desktop and browser.
[Create a project](docs/pipeline.md) from your own USA disc. Inspect raw
files, edit working copies, compare them with the original and choose
individual assets or whole packs for Enhanced.

The repository also builds 13 menu languages, nine Mod API v1 Luau packs,
the Remaster kit and custom texture replacements. `build.py` produces
`languages.pk4` and the nine script packs. Add `--remaster` for `remaster.zip`.

**No game data is included.** This independent fan project has no affiliation
with or endorsement from Capcom. *Breath of Fire* is a Capcom trademark.

[Enhanced desktop releases](https://github.com/raulcorreia7/bof3-downloads/releases) ·
[Mod Packs releases](https://github.com/raulcorreia7/bof3-mods/releases) ·
[Changelog](CHANGELOG.md)

This repository is the pack source and build tree. Published pack archives and the public
`catalog.toml` live in the [bof3-mods releases](https://github.com/raulcorreia7/bof3-mods/releases);
legacy preview tags and the `v0.3.0` source tag here are kept for history.

The [full pipeline](docs/pipeline.md) prepares 20 interchangeable 4× editions.
A complete USA build has 236 texture archives and three display presets per
edition. [Mix & play](docs/play.md) can narrow that selection to the exact
keys behind a character, map or spell. See [the editor guide](docs/studio.md)
for the shared workspace, hot reload and local network access.

## Packs

| Source                                    | What it holds                                                                                                                                                |
| ----------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| [Overlay languages](locales/README.md)    | 13 catalogs in Gameplay → Language, with regional fonts where needed                                                                                         |
| Mod API v1 script packs (`packs/`)        | Nine Luau v1 packs: Battle Chain, Elite Affixes, Field Triage, Haptic Feedback, Master Guard, Second Wind, Seeded Remix, Shared Training, Tactical Hard Mode |
| Remaster kit (`remaster/`, `remaster.py`) | `remaster.zip` with the Remaster profile, light profile and offline generator for a private font page                                                        |
| [Faithful base 4×](docs/faithful.md)      | 122 independently selectable USA texture packs, an optional 4× preset, capture and terrain tools, and editable map exports                                  |
| Texture pack builder (`texture_pack.py`)  | Tooling to turn custom `--dump-textures` captures and upscaled PNGs into selectable texture `.pk4` packs                                                    |
| [Opening movie pack](docs/opening-movie.md) | `opening_pack.py` packages user-supplied 60fps MPEG-1 opening streams into an optional `movie = true` `.pk4` (no video data stored or bundled)              |
| [Modern atmosphere](packs/modern-atmosphere/README.md) | Seven artist-editable `schema = 1` lighting, weather, and particle presets (`dauna-mine`, `cedar-woods`, `rhapala`, `desert`, `volcano`, `caer-xhan`, `camp-night`) |
| [Brightmaps](packs/brightmaps/README.md) | 13 declarative `schema = 1` spectral brightmap rule files, legacy-to-modern `mapping.toml`, and `tools/generate_brightmaps.py` (`--all-categories` for `_e`, `_n`, `_orm`, and JSON report; enabled by default) |
| [Widescreen UI & HUD](packs/widescreen-hud/README.md) | Default-enabled `schema = 1` Hor+ layout profiles (`16:10` to `32:9`), azure and gold theme palette, and deterministic 9-slice RGBA UI skins built by `tools/generate_widescreen_hud.py` |
| [Artist workflow](docs/artist-workflow.md) | Zero-code guide: BOF3 Studio, ComfyUI/chaiNNer, `tools/modernize_assets.py` companion PBR generator, `tools/generate_brightmaps.py` brightmaps, `--dev-mode` preview, and `.pk4` sharing |
| [Catalog tooling](docs/hosting-a-catalog.md) | `catalog.py` packs mods, generates schema 1 `catalog.toml` files, and validates HTTPS, SFTP, `file://`, loopback HTTP, or relative catalogs                |
| [Example mods](examples/README.md)          | Minimal template mods (`hello-toast`, `clean-profile`), kept separate from official `packs/` and catalog tooling                                           |

The language packs cover 397 menu strings. New 0.6 settings may fall back to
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
python3 -m unittest test_faithful test_opening_pack test_catalog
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

The built pack declares `schema = 1`, `textures = true`, and writes a `profile.toml` in the
unified `schema_version = 1` nested format: 4x texture scaling for all textures, nearest texture
filtering, bicubic output, precise geometry, debanding, 24-bit color and chroma smoothing. Copy
it to the game's `mods/` folder and toggle it under Gameplay → Mods.

## License

MITNC-1.0; see [LICENSE](LICENSE). Language packs with extra glyphs carry their font licenses
(SIL Open Font License) in `assets/FONT-LICENSE.txt`.

[Contributor workflow and engineering rules](CONTRIBUTING.md) · [Agent guide](AGENTS.md)
