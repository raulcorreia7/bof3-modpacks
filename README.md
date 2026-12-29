# Breath of Fire III Enhanced mod pack sources

**BOF3 projects:**
[Decompilation](https://github.com/raulcorreia7/bof3-decomp) ·
[Classic](https://github.com/raulcorreia7/bof3-classic) ·
[Enhanced](https://github.com/raulcorreia7/bof3-enhanced) ·
[Downloads](https://github.com/raulcorreia7/bof3-downloads) ·
[Tools](https://github.com/raulcorreia7/bof3-tools) ·
[Player](https://github.com/raulcorreia7/bof3-player) ·
[Mod packs](https://github.com/raulcorreia7/bof3-modpacks) ·
[Mod releases](https://github.com/raulcorreia7/bof3-mods) ·
[Previews](https://raulcorreia7.github.io/bof3-previews/) ·
[Wiki](https://github.com/raulcorreia7/bof3-wiki) ·
[Status](https://github.com/raulcorreia7/bof3-status)

Source and build tree for the optional `.pk4` packs of *Breath of Fire III* Enhanced: 13 menu
languages, brightmaps and the widescreen HUD. It also holds the tools for making your own texture,
movie and mod packs. Classic does not load packs.

**No game data is included.** Bring your own US PlayStation disc image (`SLUS-00422`). This
independent fan project has no affiliation with or endorsement from Capcom. *Breath of Fire* is a
Capcom trademark.

## 30-second quick install

- **Option 1 (Easiest: In-game mod store):** Open **Gameplay → Mods → Browse** in *Breath of
  Fire III* Enhanced. It loads `catalog.toml` from
  [bof3-mods releases](https://github.com/raulcorreia7/bof3-mods/releases/latest) automatically for
  one-click install.
- **Option 2 (One-folder manual install):** Download the `.pk4` files you want from
  [bof3-mods releases](https://github.com/raulcorreia7/bof3-mods/releases/latest), verify them
  against `SHA256SUMS.txt`, and copy them into the `mods/` folder beside `bof3-enhanced`. Leave
  archives packed; do not unzip them. Enhanced already includes `languages/languages.pk4`; download
  it again only for a newer build, and place it in `languages/` instead of `mods/`. Enable packs
  under **Gameplay → Mods** and choose a language under **Gameplay → Language**.

To update or remove a pack, disable it in **Gameplay → Mods**, close Enhanced, replace or delete
the file, and start Enhanced again. [Changelog](CHANGELOG.md)

## What is here

| Source                                                | What it holds                                                                                                                                  |
| ----------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------- |
| [Overlay languages](locales/README.md)                | 13 catalogs with 494 menu strings and 758 game-data entries each, plus regional fonts where needed                                              |
| [Brightmaps](packs/brightmaps/README.md)              | 13 declarative `schema = 1` rule files for lighting, a legacy-to-modern `mapping.toml`, and `tools/generate_brightmaps.py`                      |
| [Widescreen UI and HUD](packs/widescreen-hud/README.md) | `schema = 1` layouts from `4:3` to `32:9`, the Azure Brass Classic theme, and 9-slice UI skins from `tools/generate_widescreen_hud.py`         |
| [Faithful base 4×](docs/faithful.md)                  | 122 selectable USA texture packs, an optional 4× preset, capture and terrain tools, and editable map exports                                   |
| Texture pack builder (`texture_pack.py`)              | Turns `--dump-textures` captures and upscaled PNGs into selectable texture `.pk4` packs                                                         |
| [Opening movie pack](docs/opening-movie.md)           | `opening_pack.py` packs your own 60fps MPEG-1 opening into an optional `.pk4`; no video data is stored or bundled                               |
| [Artist workflow](docs/artist-workflow.md)            | A zero-code guide: Studio, ComfyUI or chaiNNer, `tools/modernize_assets.py` for PBR companions, `--dev-mode` previews, and sharing `.pk4` files |
| [Catalog tooling](docs/hosting-a-catalog.md)          | `catalog.py` packs mods, writes `schema = 1` `catalog.toml` files, and validates HTTPS, SFTP, `file://`, loopback and relative catalogs         |
| [Example mods](examples/README.md)                    | Minimal templates (`hello-toast`, `clean-profile`), kept apart from the official `packs/`                                                       |

[BOF3 Studio](docs/studio.md) is a Rust editor for desktop and browser.
[Create a project](docs/pipeline.md) from your own USA disc, inspect raw files, edit working copies,
compare them with the original, and export individual assets or whole packs. The
[full pipeline](docs/pipeline.md) prepares 20 interchangeable 4× editions; a complete USA build has
236 texture archives and three display presets per edition. [Mix and play](docs/play.md) narrows
that to the exact keys behind a character, map or spell.

## Build

Python 3.11 or newer builds `languages.pk4`, `brightmaps.pk4` and `widescreen-hud.pk4` and runs the
checks:

```sh
python3 build.py dist
python3 tests/test_packs.py dist
python3 -m unittest discover -s tests
```

[Build and verify the packs](docs/building.md) explains each check.

## Make a 4× texture pack

The [Faithful pack guide](docs/faithful.md) covers independent ComfyUI packs and the optional 4×
preset. `texture_pack.py` prepares and packs selectable Enhanced texture mods. Capture the original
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

## Provenance

This project and the underlying [bof3-decomp](https://github.com/raulcorreia7/bof3-decomp)
decompilation started over from a clean slate and contain no code from `loopyd`. Earlier work by
`loopyd` prior to that restart was limited in scope, consisting mainly of an EMI extractor
(`emi-ex`) alongside early code that required continuous cleanup and removal rather than being
carried forward.

Separately, [loopyd/bof3-decompilation](https://github.com/loopyd/bof3-decompilation) is an
unauthorized external project published from a snapshot of private `rebof3-simple` work (its
earliest 324 commits from April to July 2026 are authored by `raulcorreia7`) without permission. A
pull request to remove that private infrastructure
([loopyd/bof3-decompilation#2](https://github.com/loopyd/bof3-decompilation/pull/2)) was closed
without being merged. That repository is unaffiliated with this project.

## License

MIT + NO CLAUDE License (MITNC-1.0); see [LICENSE](LICENSE). Language packs with extra glyphs
carry their font licenses (SIL Open Font License) in `assets/FONT-LICENSE.txt`.

[Contributor workflow and engineering rules](CONTRIBUTING.md) · [Agent guide](AGENTS.md)
