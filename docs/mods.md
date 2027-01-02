# Mod packs: catalog, install, and composition

Pack sources, build scripts, and tests live here. Official archives and `catalog.toml` publish
from [bof3-mods](https://github.com/raulcorreia7/bof3-mods).

## Install

1. Install BOF3 Enhanced from the [latest release](https://github.com/raulcorreia7/bof3-enhanced/releases/latest)
   with your own US disc image (`SLUS-00422`). Classic does not load packs.
2. In-game: open **System -> Mods** to install from `catalog.toml` with SHA-256 verification.
3. Manual: download the `.zip` (or legacy `.pk4`) archive from
   [bof3-mods releases](https://github.com/raulcorreia7/bof3-mods/releases/latest), verify its
   size and SHA-256 against `SHA256SUMS.txt`, copy it into `mods/` without unzipping, and enable it
   under **System -> Mods**.
4. To update or remove a pack, disable it under **System -> Mods**, close Enhanced, replace or
   delete the archive, and restart.
5. From source: run `make check` (Python 3.11+ stdlib only) to build `languages.zip`,
   `brightmaps.zip`, and `widescreen-hud.zip`. See [building.md](building.md).

## Contribute

- Feedback and bug reports go in [bof3-mods Discussions](https://github.com/raulcorreia7/bof3-mods/discussions).
- Pack sources, schemas, and tests live here; follow [CONTRIBUTING.md](../CONTRIBUTING.md) and run
  `dprint check`, `make format-check`, `make lint`, and `make check`.
- Catalog entries and release checksums live in [bof3-mods](https://github.com/raulcorreia7/bof3-mods).
- Visual changes require before and after previews in
  [bof3-previews](https://github.com/raulcorreia7/bof3-previews).
- Engine changes go to [bof3-enhanced](https://github.com/raulcorreia7/bof3-enhanced).

For custom texture packs, see [artist-workflow.md](artist-workflow.md). Split texture archives
above 1,000 entries or 64 MiB.

## Pack index

Four active packs own separate axes with `conflicts = []` and compose in any subset:

| Pack                                       | Id               | Category     | Tags                                | Default | Archive              | Preview                                                                                                   | Discussion                                                      |
| ------------------------------------------ | ---------------- | ------------ | ----------------------------------- | ------- | -------------------- | --------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------- |
| [Brightmaps](#mod-brightmaps)              | `brightmaps`     | `brightmaps` | `lighting`, `emissive`, `materials` | yes     | `brightmaps.zip`     | [Radiance Bleed Fix](https://raulcorreia7.github.io/bof3-previews/?project=enhanced&track=radiance-bleed) | [#18](https://github.com/raulcorreia7/bof3-mods/discussions/18) |
| [Languages](#mod-languages)                | `languages`      | `language`   | `localization`, `fonts`, `text`     | no      | `languages.zip`      | [Modern Font & UI](https://raulcorreia7.github.io/bof3-previews/?project=enhanced&track=modern-font)      | [#21](https://github.com/raulcorreia7/bof3-mods/discussions/21) |
| [Opening Movie 60fps](#mod-opening-60fps)  | `opening-60fps`  | `movie`      | `movie`, `video`, `optional`        | no      | `opening-60fps.zip`  | [Gallery](https://raulcorreia7.github.io/bof3-previews/)                                                  | [#24](https://github.com/raulcorreia7/bof3-mods/discussions/24) |
| [Widescreen UI & HUD](#mod-widescreen-hud) | `widescreen-hud` | `ui`         | `ui`, `hud`, `layout`               | yes     | `widescreen-hud.zip` | [Mods Manager UI](https://raulcorreia7.github.io/bof3-previews/?project=enhanced&track=mods-ui)           | [#29](https://github.com/raulcorreia7/bof3-mods/discussions/29) |

Check [bof3-mods/catalog.toml](https://github.com/raulcorreia7/bof3-mods/blob/main/catalog.toml)
for current release URLs, byte sizes, and SHA-256 digests. Earlier gameplay, atmosphere, theme, and
haptic packs are retired and absent from the active catalog.

## Example profiles

| Profile     | Active packs                                    | Use case                                                  |
| ----------- | ----------------------------------------------- | --------------------------------------------------------- |
| `minimal`   | `brightmaps`, `widescreen-hud`                  | Default visual baseline without movie or language changes |
| `localized` | `brightmaps`, `widescreen-hud`, `languages`     | Baseline plus 13-language catalogs and regional fonts     |
| `cinematic` | `brightmaps`, `widescreen-hud`, `opening-60fps` | Baseline plus optional 60fps opening movie                |
| `full`      | all four packs                                  | Every axis enabled with zero conflicts                    |

## Official packs

<a name="mod-brightmaps" id="mod-brightmaps"></a>

### Brightmaps

Declarative spectral brightmap rules and lighting mappings under `packs/brightmaps/`. Enabled by
default. Crystal rules keep hue-locked amethyst emission without green or cyan washout. See
[packs/brightmaps/README.md](../packs/brightmaps/README.md).

<a name="mod-languages" id="mod-languages"></a>

### Languages

Menu and game text in 13 languages under `locales/`. Bundled as `languages/languages.zip` in
Enhanced; select a language under **System -> Language & Packs -> Language**. See
[locales/README.md](../locales/README.md).

<a name="mod-opening-60fps" id="mod-opening-60fps"></a>

### Opening Movie 60fps

Optional 60fps MPEG-1 opening movie pack built from your own video via `opening_pack.py`. After
enabling it, pick `auto` or `1080` under **Display -> Opening Movie** and restart Enhanced. See
[opening-movie.md](opening-movie.md).

<a name="mod-widescreen-hud" id="mod-widescreen-hud"></a>

### Widescreen UI & HUD

Aspect-aware Hor+ HUD layouts, 9-slice UI skins, and safe zones under `packs/widescreen-hud/`.
Enabled by default. See [packs/widescreen-hud/README.md](../packs/widescreen-hud/README.md).

## Templates

Minimal starters live in `examples/`, separate from official packs:

| Template      | Id              | Purpose                                                           | Docs                                                  |
| ------------- | --------------- | ----------------------------------------------------------------- | ----------------------------------------------------- |
| Hello Toast   | `hello-toast`   | Starter Luau script showing a toast when battle starts            | [examples/hello-toast/](../examples/hello-toast/)     |
| Clean Profile | `clean-profile` | Starter `schema_version = 1` display profile (2x, sharp bilinear) | [examples/clean-profile/](../examples/clean-profile/) |
