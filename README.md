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

Source and build tree for the optional `.zip` packs (with legacy `.pk4` read support) of
*Breath of Fire III* Enhanced: 13 menu languages, brightmaps, and the widescreen HUD, plus tools
for building texture, movie, and mod packs. Classic does not load packs.

**No game data is included.** Bring your own US PlayStation disc image (`SLUS-00422`). This
independent fan project has no affiliation with or endorsement from Capcom. *Breath of Fire* is a
Capcom trademark.

## Previews

[BOF3 Previews](https://raulcorreia7.github.io/bof3-previews/) hosts live before and after tracks
for mod UI, lighting, and localization. `docs/assets/localization_coverage.svg` shows catalog
coverage (see [locales/README.md](locales/README.md)).

## Install mods

### In-game install

Open **System -> Mods** in Enhanced. It reads `catalog.toml` from
[bof3-mods releases](https://github.com/raulcorreia7/bof3-mods/releases/latest) for one-click
download, SHA-256 verification, and install.

### Manual install

Copy `.zip` (or legacy `.pk4`) archives into Enhanced's `mods/` folder without unzipping:

| Platform                  | Default `mods/` folder                          |
| ------------------------- | ----------------------------------------------- |
| Linux / Steam Deck        | `~/.local/share/bof3-port/mods/`                |
| Windows                   | `%APPDATA%\bof3-port\mods\`                     |
| macOS                     | `~/Library/Application Support/bof3-port/mods/` |
| Portable (`portable.txt`) | `<install-dir>/mods/`                           |

Fetch and verify the two default-on packs on Linux, Steam Deck, or macOS:

```sh
if [ "$(uname -s)" = Darwin ]; then
  MODS="${MODS:-$HOME/Library/Application Support/bof3-port/mods}"
  VERIFY="shasum -a 256 -c -"
else
  MODS="${MODS:-$HOME/.local/share/bof3-port/mods}"
  VERIFY="sha256sum -c -"
fi
mkdir -p "$MODS" && cd "$MODS" && \
  for f in brightmaps.zip widescreen-hud.zip; do \
    curl -fsSLO "https://github.com/raulcorreia7/bof3-mods/releases/latest/download/$f"; \
  done && \
  curl -fsSL "https://github.com/raulcorreia7/bof3-mods/releases/latest/download/SHA256SUMS.txt" | \
    grep -E " (brightmaps|widescreen-hud)\.zip$" | $VERIFY
```

Enable packs under **System -> Mods**. Enhanced bundles `languages/languages.zip`; choose a
language under **System -> Language & Packs -> Language**. To update or remove a pack, disable it,
close Enhanced, replace or delete the archive, and restart. [Changelog](CHANGELOG.md)

## Pack catalog

Every pack uses `schema = 1` with `conflicts = []`. See [docs/mods.md](docs/mods.md) for full
details, previews, and discussions.

| Pack                                                      | Archive              | Category     | Default  | Preview                                                                                              | Discuss                                                         |
| --------------------------------------------------------- | -------------------- | ------------ | -------- | ---------------------------------------------------------------------------------------------------- | --------------------------------------------------------------- |
| [Menu & Game Languages](locales/README.md)                | `languages.zip`      | `language`   | Bundled  | [Modern Font & UI](https://raulcorreia7.github.io/bof3-previews/?view=tracks&track=modern-font)      | [#21](https://github.com/raulcorreia7/bof3-mods/discussions/21) |
| [Brightmaps & Lighting Rules](packs/brightmaps/README.md) | `brightmaps.zip`     | `brightmaps` | Enabled  | [Radiance Bleed Fix](https://raulcorreia7.github.io/bof3-previews/?view=tracks&track=radiance-bleed) | [#18](https://github.com/raulcorreia7/bof3-mods/discussions/18) |
| [Widescreen UI & HUD](packs/widescreen-hud/README.md)     | `widescreen-hud.zip` | `ui`         | Enabled  | [Mods Manager UI](https://raulcorreia7.github.io/bof3-previews/?view=tracks&track=mods-ui)           | [#29](https://github.com/raulcorreia7/bof3-mods/discussions/29) |
| [Opening Movie 60fps](docs/opening-movie.md)              | `opening-60fps.zip`  | `movie`      | Optional | [Gallery](https://raulcorreia7.github.io/bof3-previews/)                                             | [#24](https://github.com/raulcorreia7/bof3-mods/discussions/24) |
| [Hello Toast](examples/README.md)                         | `hello-toast`        | `example`    | Template | [Mods Manager UI](https://raulcorreia7.github.io/bof3-previews/?view=tracks&track=mods-ui)           | -                                                               |
| [Clean Profile](examples/README.md)                       | `clean-profile`      | `example`    | Template | [Mods Manager UI](https://raulcorreia7.github.io/bof3-previews/?view=tracks&track=mods-ui)           | -                                                               |

## Tools and docs

| Source                                       | What it holds                                                              |
| -------------------------------------------- | -------------------------------------------------------------------------- |
| [Pack guide](docs/mods.md)                   | Official packs, install steps, and composition profiles                    |
| [Faithful base 4x](docs/faithful.md)         | 122 USA texture packs, optional 4x preset, capture and terrain tools       |
| [Artist workflow](docs/artist-workflow.md)   | Source preparation, `tools/modernize_assets.py`, brightmaps, and HUD skins |
| [Catalog tooling](docs/hosting-a-catalog.md) | `catalog.py` packing, `catalog.toml` generation, and URL validation        |
| [Building and tests](docs/building.md)       | Local verification and reproducible build checks                           |
| [Example mods](examples/README.md)           | Minimal `hello-toast` and `clean-profile` templates                        |

## Build

Python 3.11+ with only the standard library builds and checks `languages.zip`, `brightmaps.zip`,
and `widescreen-hud.zip`:

```sh
make doctor   # check Python 3.11+ and optional linter tools
make check    # dual reproducible builds plus pack, locale, and unit tests
```

Direct Python sequence:

```sh
python3 build.py dist
python3 tests/test_packs.py dist
python3 -m unittest discover -s tests
```

## Make a 4x texture pack

Capture textures with `bof3-enhanced --dump-textures DIR --set video.texture_scale=4x --set
video.texture_policy=all`, then prepare and pack:

```sh
python3 texture_pack.py prepare CAPTURES INPUTS
# Upscale inputs to 4x PNGs, then pack:
python3 texture_pack.py build CAPTURES UPSCALED out/ui-fonts-upscale.zip \
  --selection INPUTS/selection.json
```

Copy the archive into `mods/` and enable it under **System -> Mods**. See
[docs/faithful.md](docs/faithful.md) for the full 4x workflow.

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
carry SIL Open Font License notices in `assets/FONT-LICENSE.txt`.

[Contributing](CONTRIBUTING.md) · [Agent guide](AGENTS.md)
