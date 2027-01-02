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

Source and build tree for the optional `.zip` packs (with legacy `.pk4` compatibility) of *Breath of Fire III* Enhanced: 13 menu
languages, brightmaps and the widescreen HUD. It also holds the tools for making your own texture,
movie and mod packs. Classic does not load packs.

**No game data is included.** Bring your own US PlayStation disc image (`SLUS-00422`). This
independent fan project has no affiliation with or endorsement from Capcom. *Breath of Fire* is a
Capcom trademark.

## Previews

[BOF3 Previews](https://raulcorreia7.github.io/bof3-previews/) hosts the live before/after gallery
for the mod manager UI, lighting, and localization tracks. `docs/assets/localization_coverage.svg`
is committed for localization coverage (see [locales/README.md](locales/README.md)).

## Install mods

### 1-click in-game install

Open **System → Mods** (or the in-game mod store) in *Breath of Fire III* Enhanced. It reads `catalog.toml` from
[bof3-mods releases](https://github.com/raulcorreia7/bof3-mods/releases/latest) automatically for
one-click download, SHA-256 verification, and install.

### 1-command CLI or drag-and-drop install

Copy `.zip` (or legacy `.pk4`) archives straight into your Enhanced `mods/` folder without unzipping them:

| Platform | Default `mods/` folder |
| --- | --- |
| Linux / Steam Deck | `~/.local/share/bof3-port/mods/` |
| Windows | `%APPDATA%\bof3-port\mods\` |
| macOS | `~/Library/Application Support/bof3-port/mods/` |
| Portable (any OS, with `portable.txt`) | `<install-dir>/mods/` |

On Linux, Steam Deck, or macOS, fetch and verify the two default-on packs in one command:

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

Enable installed packs under **System → Mods**. Enhanced already bundles
`languages/languages.zip`; download it again only for a newer build and place it in `languages/`
beside `bof3-enhanced`, then pick a language under **System → Language & Packs → Language**.

To update or remove a pack, disable it in **System → Mods**, close Enhanced, replace or delete
the archive, and start Enhanced again. [Changelog](CHANGELOG.md)

## Pack catalog

Every pack uses unified base schema `1`. The [pack guide](docs/mods.md) lists every official pack
with its archive, preview, GitHub Discussion, reproduction steps, and contribution notes. Preview
comparisons are in the [BOF3 Previews gallery](https://raulcorreia7.github.io/bof3-previews/).

| Pack | Archive | Category & tags | Benefit | Default | Preview | Discuss |
| --- | --- | --- | --- | --- | --- | --- |
| [Menu & Game Languages](locales/README.md) | `languages.zip` | `language` · `localization`, `fonts`, `text` | 13 menu and game-data languages (1,218 UI strings, 758 game entries each) with regional bitmap fonts | Bundled | [Modern Font & UI](https://raulcorreia7.github.io/bof3-previews/?view=tracks&track=modern-font) | [#21](https://github.com/raulcorreia7/bof3-mods/discussions/21) |
| [Brightmaps & Lighting Rules](packs/brightmaps/README.md) | `brightmaps.zip` | `brightmaps` · `lighting`, `emissive`, `materials` | 13 declarative rule files and lighting mappings for crystals, flames, spells, and consoles (UI safe) | Enabled | [Radiance Bleed Fix](https://raulcorreia7.github.io/bof3-previews/?view=tracks&track=radiance-bleed) | [#18](https://github.com/raulcorreia7/bof3-mods/discussions/18) |
| [Widescreen UI & HUD](packs/widescreen-hud/README.md) | `widescreen-hud.zip` | `ui` · `ui`, `hud`, `layout` | Hor+ HUD layouts from `4:3` to `32:9`, safe zones, and azure-brass 9-slice UI skins | Enabled | [Mods Manager UI](https://raulcorreia7.github.io/bof3-previews/?view=tracks&track=mods-ui) | [#29](https://github.com/raulcorreia7/bof3-mods/discussions/29) |
| [Opening Movie 60fps](docs/opening-movie.md) | `opening-60fps.zip` | `movie` · `movie`, `video`, `optional` | Packages your own 720p, 1080p, or 1440p MPEG-1 opening stream (no video stored here; restart required) | Optional | [Gallery](https://raulcorreia7.github.io/bof3-previews/) | [#24](https://github.com/raulcorreia7/bof3-mods/discussions/24) |
| [Hello Toast](examples/README.md) | `hello-toast` | `example` · `script`, `luau` | Starter Luau script mod that shows a toast notification when battle starts | Template | [Mods Manager UI](https://raulcorreia7.github.io/bof3-previews/?view=tracks&track=mods-ui) | - |
| [Clean Profile](examples/README.md) | `clean-profile` | `example` · `profile`, `display` | Starter `schema_version = 1` display profile setting 2x resolution and sharp bilinear scaling | Template | [Mods Manager UI](https://raulcorreia7.github.io/bof3-previews/?view=tracks&track=mods-ui) | - |

The four active packs own orthogonal axes (lighting, language, movie, UI), declare
`conflicts = []`, and compose in any subset without duplicate IDs, keys, or rule conflicts.

## Tools and docs

| Source | What it holds |
| --- | --- |
| [Pack guide](docs/mods.md) | Every official pack with its archive, preview, GitHub Discussion, reproduction steps, and contribution notes |
| [Faithful base 4×](docs/faithful.md) | 122 selectable USA texture packs, an optional 4× preset, capture and terrain tools, and editable map exports |
| Texture pack builder (`texture_pack.py`) | Turns `--dump-textures` captures and upscaled PNGs into selectable texture `.zip` (or legacy `.pk4`) packs |
| [Artist workflow](docs/artist-workflow.md) | Zero-code guide: Studio, ComfyUI or chaiNNer, `tools/modernize_assets.py` for PBR companions, `--dev-mode` previews, and sharing packs |
| [Catalog tooling](docs/hosting-a-catalog.md) | `catalog.py` packs mods, writes `schema = 1` `catalog.toml` files, and validates HTTPS, SFTP, `file://`, loopback, and relative catalogs |
| [Example mods](examples/README.md) | Minimal templates (`hello-toast`, `clean-profile`), kept separate from official `packs/` |

[BOF3 Studio](docs/studio.md) is a Rust editor for desktop and browser, paired
with WebAssembly modpack cooking in [bof3-tools](https://github.com/raulcorreia7/bof3-tools)
and [BOF3 Previews](https://raulcorreia7.github.io/bof3-previews/).
[Create a project](docs/pipeline.md) from your own USA disc, inspect raw files, edit working copies,
compare them with the original, and export individual assets or whole packs. The
[full pipeline](docs/pipeline.md) prepares 20 interchangeable 4× editions; a complete USA build has
236 texture archives and three display presets per edition. [Mix and play](docs/play.md) narrows
that to the exact keys behind a character, map or spell.

## Build

From a fresh clone, Python 3.11 or newer with only the standard library builds `languages.zip`,
`brightmaps.zip` and `widescreen-hud.zip` and runs the checks:

```sh
git clone https://github.com/raulcorreia7/bof3-modpacks.git
cd bof3-modpacks
make doctor   # check Python 3.11+ and optional linter tools
make check    # reproducible dual-build packs and unit tests
```

The direct Python sequence is:

```sh
python3 build.py dist
python3 tests/test_packs.py dist
python3 -m unittest discover -s tests
```

No lockfile or third-party packages are needed for `make check`; `ruff`, `stylua`, `selene`, and the
Luau analyzers are optional linter tools. [Build and verify the packs](docs/building.md) explains
each check.

## Make a 4× texture pack

The [Faithful pack guide](docs/faithful.md) covers independent ComfyUI packs and the optional 4×
preset. `texture_pack.py` prepares and packs selectable Enhanced texture mods. Capture the original
textures with `bof3-enhanced --dump-textures DIR --set video.texture_scale=4x --set
video.texture_policy=all` (those `video.*` names are Enhanced's CLI setting IDs), then:

```sh
python3 texture_pack.py prepare CAPTURES INPUTS
# Upscale inputs to 4x PNGs (e.g. ComfyUI ImageScaleBy, upscale_method=bicubic, scale_by=4.0).
python3 texture_pack.py build CAPTURES UPSCALED out/ui-fonts-upscale.zip \
  --selection INPUTS/selection.json
```

The built pack declares `schema = 1`, `textures = true`, and writes a `profile.toml` in the
unified `schema_version = 1` nested format: 4x texture scaling for all textures, nearest texture
filtering, bicubic output, precise geometry, debanding, 24-bit color and chroma smoothing. Copy
it to the game's `mods/` folder and toggle it under **System → Mods**.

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
