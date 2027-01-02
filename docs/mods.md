# Mod packs: catalog, install, reproduction, and discussions

This repository holds the pack sources, build scripts, and verification tools. [bof3-mods](https://github.com/raulcorreia7/bof3-mods) publishes the official archives and `catalog.toml`. Each active official pack has a GitHub Discussion in [bof3-mods Discussions](https://github.com/raulcorreia7/bof3-mods/discussions). This guide lists every active pack with its archive, preview, discussion, reproduction steps, and contribution path.

## Prerequisites and installation

1. Install BOF3 Enhanced from the [latest release](https://github.com/raulcorreia7/bof3-enhanced/releases/latest) and provide your own US PlayStation disc image (`SLUS-00422`). No retail game data is bundled. Classic does not load mod packs.
2. In-game: open **Gameplay → Mods → Browse** in Enhanced. It reads `catalog.toml` from [bof3-mods](https://github.com/raulcorreia7/bof3-mods) for one-click download, SHA-256 verification, and install.
3. Manual: download the `.zip` (or legacy `.pk4`) from its release, verify its byte count and SHA-256, copy it into the `mods/` folder beside the Enhanced executable (or the per-user mods folder on Linux, Windows, and macOS), leave it packed, and enable it under **Gameplay → Mods**.
4. To update or remove a pack, disable it under **Gameplay → Mods**, close Enhanced, replace or delete the archive, and start Enhanced again.
5. From source for active packs, use Python 3.11 or newer from the repository root: `python3 build.py dist`, `python3 tests/test_packs.py dist`, and `python3 -m unittest discover -s tests`. See [building.md](building.md). `build.py` writes `languages.zip`, `brightmaps.zip`, and `widescreen-hud.zip`; `opening_pack.py` builds the optional movie pack from your own MPEG-1 stream.

## How to discuss and contribute

- Feedback, bugs, balance ideas, and migration questions belong in each pack's GitHub Discussion. The [bof3-mods Discussions](https://github.com/raulcorreia7/bof3-mods/discussions) list collects every official pack thread.
- Pack sources, schemas, and tests live here. Read [CONTRIBUTING.md](../CONTRIBUTING.md); keep pack output deterministic; run the build and test commands above, plus `make format-check` and `make lint` when available.
- Catalog entries, releases, and checksums live in [bof3-mods](https://github.com/raulcorreia7/bof3-mods). Update `catalog.toml` and release assets together; run `make doctor`, `make validate`, `make check`, and `make release-check`.
- Visual changes also need before/after previews and a PR in [bof3-previews](https://github.com/raulcorreia7/bof3-previews), following its [CONTRIBUTING.md](https://github.com/raulcorreia7/bof3-previews/blob/main/CONTRIBUTING.md).
- Pull requests for a pack include the preview link, its discussion link, steps to reproduce, and contribution notes. Engine-side feature changes go to [bof3-enhanced](https://github.com/raulcorreia7/bof3-enhanced).

For custom texture packs, follow the [companion generation and validation steps](artist-workflow.md#3-generate-companion-pbr-maps-and-a-pack). Verify the original render keys and split texture archives above 1,000 entries or 64 MiB.

## Pack index

The active catalog is four orthogonal packs. Each owns one axis, declares `category`, `tags`, `conflicts = []`, and `default_enabled`, and composes with any subset of the others without duplicate IDs, keys, or rule conflicts.

| Pack | Id | Axis | Category | Tags | Default enabled | Conflicts | Preview | Discussion |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| [Brightmaps](#mod-brightmaps) | `brightmaps` | lighting | brightmaps | `lighting`, `emissive`, `materials` | yes | none | [Radiance Bleed Fix](https://raulcorreia7.github.io/bof3-previews/?project=enhanced&track=radiance-bleed) | [#18](https://github.com/raulcorreia7/bof3-mods/discussions/18) |
| [Languages](#mod-languages) | `languages` | language | language | `localization`, `fonts`, `text` | no | none | [Modern Font & UI](https://raulcorreia7.github.io/bof3-previews/?project=enhanced&track=modern-font) | [#21](https://github.com/raulcorreia7/bof3-mods/discussions/21) |
| [Opening Movie 60fps](#mod-opening-60fps) | `opening-60fps` | movie | movie | `movie`, `video`, `optional` | no | none | [Preview gallery](https://raulcorreia7.github.io/bof3-previews/) | [#24](https://github.com/raulcorreia7/bof3-mods/discussions/24) |
| [Widescreen UI & HUD](#mod-widescreen-hud) | `widescreen-hud` | ui | ui | `ui`, `hud`, `layout` | yes | none | [Mods Manager UI](https://raulcorreia7.github.io/bof3-previews/?project=enhanced&track=mods-ui) | [#29](https://github.com/raulcorreia7/bof3-mods/discussions/29) |

The historical v0.4.0 release retains earlier gameplay, atmosphere, theme, and haptic archives for older builds. Those packs are retired, absent from the active catalog and index, and never rebuilt from current sources.

## Composable example profiles

These tiny subsets show the intended composition model; every subset is valid.

| Profile | Active packs | Use case |
| --- | --- | --- |
| `minimal` | `brightmaps`, `widescreen-hud` | Default-enabled visual baseline without movie or language changes. |
| `localized` | `brightmaps`, `widescreen-hud`, `languages` | Baseline plus 13-language catalogs and regional fonts. |
| `cinematic` | `brightmaps`, `widescreen-hud`, `opening-60fps` | Baseline plus the optional 60fps opening movie. |
| `full` | all four packs | Every orthogonal axis enabled with zero conflicts. |

## Official packs

<a name="mod-brightmaps" id="mod-brightmaps"></a>

### Brightmaps

Declarative spectral brightmap rules and legacy-to-modern lighting mappings.

- **Pack id:** `brightmaps`
- **Category:** brightmaps
- **Tags:** `lighting`, `emissive`, `materials`
- **Conflicts:** none
- **Version:** 1.0.0
- **Status:** Active and default enabled; built from `packs/brightmaps/` in bof3-modpacks.
- **Archive:** [`brightmaps.pk4`](https://github.com/raulcorreia7/bof3-mods/releases/download/v0.4.0/brightmaps.pk4) (15764 bytes, SHA-256 `731d95813ad3338c1ee0ee80df9d808b48540a121d15bca37f1b2044fbbe2b78`)
- **Default enabled:** yes
- **Preview:** [Radiance Bleed Fix](https://raulcorreia7.github.io/bof3-previews/?project=enhanced&track=radiance-bleed)
- **Discussion:** [#18](https://github.com/raulcorreia7/bof3-mods/discussions/18)
- **Pack docs:** [packs/brightmaps/README.md](https://github.com/raulcorreia7/bof3-modpacks/blob/main/packs/brightmaps/README.md)
- **Catalog:** https://github.com/raulcorreia7/bof3-mods/blob/main/catalog.toml

#### How to reproduce

Open **Gameplay → Mods → Browse**, install **Brightmaps**, and confirm it is enabled under **Gameplay → Mods**. It is enabled by default. Crystal rules keep subtle hue-locked purple amethyst emission with zero green or cyan washout.

To rebuild from source, run `python3 build.py dist`, `python3 tests/test_packs.py dist`, and `python3 -m unittest discover -s tests`; copy `dist/brightmaps.zip` into `mods/`.

For manual installs, verify the archive byte count and SHA-256 above, copy the `.zip` (or legacy `.pk4`) into `mods/`, leave it packed, and enable it under **Gameplay → Mods**.

#### How to contribute

- Edit sources, schemas, and tests in [bof3-modpacks](https://github.com/raulcorreia7/bof3-modpacks) (`packs/brightmaps/`), following [CONTRIBUTING.md](../CONTRIBUTING.md).
- Update `catalog.toml`, archive assets, and SHA-256/byte counts in [bof3-mods](https://github.com/raulcorreia7/bof3-mods) together; run `make doctor`, `make validate`, `make check`, and `make release-check`.
- Visual changes need before/after media in [bof3-previews](https://github.com/raulcorreia7/bof3-previews), following its [CONTRIBUTING.md](https://github.com/raulcorreia7/bof3-previews/blob/main/CONTRIBUTING.md).
- Discuss changes in this pack's [GitHub Discussion](https://github.com/raulcorreia7/bof3-mods/discussions/18); link it, the preview, the reproduction steps, and your contribution notes in the pull request.

<a name="mod-languages" id="mod-languages"></a>

### Languages

Menu and game text in 13 languages: English, Brazilian and European Portuguese, German, French, Italian, Spanish, Russian, Polish, Japanese, Simplified and Traditional Chinese, and Korean.

- **Pack id:** `languages`
- **Category:** language
- **Tags:** `localization`, `fonts`, `text`
- **Conflicts:** none
- **Version:** 1.0.0
- **Status:** Active and bundled with Enhanced; built from `locales/` in bof3-modpacks.
- **Archive:** [`languages.pk4`](https://github.com/raulcorreia7/bof3-mods/releases/download/v0.4.0/languages.pk4) (322609 bytes, SHA-256 `0a9d11f3432ed43266eda75208e15f757711d62c1c6e250248d27aff435de663`)
- **Default enabled:** no
- **Preview:** [Modern Font & UI](https://raulcorreia7.github.io/bof3-previews/?project=enhanced&track=modern-font)
- **Discussion:** [#21](https://github.com/raulcorreia7/bof3-mods/discussions/21)
- **Pack docs:** [locales/README.md](https://github.com/raulcorreia7/bof3-modpacks/blob/main/locales/README.md)
- **Catalog:** https://github.com/raulcorreia7/bof3-mods/blob/main/catalog.toml

#### How to reproduce

Enhanced bundles `languages/languages.zip`. Choose a language under **System → Language & Packs → Language**. For older builds, install the catalog archive and select the language there.

To rebuild from source, run `python3 build.py dist`, `python3 tests/test_packs.py dist`, and `python3 -m unittest discover -s tests`; copy `dist/languages.zip` into `mods/`.

For manual installs, verify the archive byte count and SHA-256 above, copy the `.zip` (or legacy `.pk4`) into `mods/`, leave it packed, and enable it under **Gameplay → Mods**.

#### How to contribute

- Edit sources, schemas, and tests in [bof3-modpacks](https://github.com/raulcorreia7/bof3-modpacks) (`locales/`), following [CONTRIBUTING.md](../CONTRIBUTING.md).
- Update `catalog.toml`, archive assets, and SHA-256/byte counts in [bof3-mods](https://github.com/raulcorreia7/bof3-mods) together; run `make doctor`, `make validate`, `make check`, and `make release-check`.
- Visual changes need before/after media in [bof3-previews](https://github.com/raulcorreia7/bof3-previews), following its [CONTRIBUTING.md](https://github.com/raulcorreia7/bof3-previews/blob/main/CONTRIBUTING.md).
- Discuss changes in this pack's [GitHub Discussion](https://github.com/raulcorreia7/bof3-mods/discussions/21); link it, the preview, the reproduction steps, and your contribution notes in the pull request.

<a name="mod-opening-60fps" id="mod-opening-60fps"></a>

### Opening Movie 60fps

Optional 60fps 1080p MPEG-1 opening movie pack.

- **Pack id:** `opening-60fps`
- **Category:** movie
- **Tags:** `movie`, `video`, `optional`
- **Conflicts:** none
- **Version:** 1.0.0
- **Status:** Active optional movie pack; built from your own MPEG-1 video with `opening_pack.py`.
- **Archive:** [`opening-60fps.pk4`](https://github.com/raulcorreia7/bof3-mods/releases/download/v0.4.0/opening-60fps.pk4) (20080688 bytes, SHA-256 `8a4a8255d1d360413dd38b2878b6db4a50d3fd9dd29dda78dfac2468dbd2f7c8`)
- **Default enabled:** no
- **Preview:** [Preview gallery](https://raulcorreia7.github.io/bof3-previews/)
- **Discussion:** [#24](https://github.com/raulcorreia7/bof3-mods/discussions/24)
- **Pack docs:** [docs/opening-movie.md](https://github.com/raulcorreia7/bof3-modpacks/blob/main/docs/opening-movie.md)
- **Catalog:** https://github.com/raulcorreia7/bof3-mods/blob/main/catalog.toml

#### How to reproduce

Open **Gameplay → Mods → Browse**, install **Opening Movie 60fps**, then choose `auto` or `1080` under **Display → Opening Movie** and restart Enhanced. To package your own MPEG-1 video, follow [docs/opening-movie.md](https://github.com/raulcorreia7/bof3-modpacks/blob/main/docs/opening-movie.md) with `opening_pack.py`.

For manual installs, verify the archive byte count and SHA-256 above, copy the `.zip` (or legacy `.pk4`) into `mods/`, leave it packed, and enable it under **Gameplay → Mods**.

#### How to contribute

- Edit sources, schemas, and tests in [bof3-modpacks](https://github.com/raulcorreia7/bof3-modpacks) (`docs/`), following [CONTRIBUTING.md](../CONTRIBUTING.md).
- Update `catalog.toml`, archive assets, and SHA-256/byte counts in [bof3-mods](https://github.com/raulcorreia7/bof3-mods) together; run `make doctor`, `make validate`, `make check`, and `make release-check`.
- Visual changes need before/after media in [bof3-previews](https://github.com/raulcorreia7/bof3-previews), following its [CONTRIBUTING.md](https://github.com/raulcorreia7/bof3-previews/blob/main/CONTRIBUTING.md).
- Discuss changes in this pack's [GitHub Discussion](https://github.com/raulcorreia7/bof3-mods/discussions/24); link it, the preview, the reproduction steps, and your contribution notes in the pull request.

<a name="mod-widescreen-hud" id="mod-widescreen-hud"></a>

### Widescreen UI & HUD

Aspect-aware Hor+ HUD layouts, azure and gold 9-slice UI skins, and safe zones.

- **Pack id:** `widescreen-hud`
- **Category:** ui
- **Tags:** `ui`, `hud`, `layout`
- **Conflicts:** none
- **Version:** 1.0.0
- **Status:** Active and default enabled; built from `packs/widescreen-hud/` in bof3-modpacks.
- **Archive:** [`widescreen-hud.pk4`](https://github.com/raulcorreia7/bof3-mods/releases/download/v0.4.0/widescreen-hud.pk4) (5344 bytes, SHA-256 `ad773651f455711ba226afc08dbff238256c9a5e2a097e906d42afed9f538f84`)
- **Default enabled:** yes
- **Preview:** [Mods Manager UI](https://raulcorreia7.github.io/bof3-previews/?project=enhanced&track=mods-ui)
- **Discussion:** [#29](https://github.com/raulcorreia7/bof3-mods/discussions/29)
- **Pack docs:** [packs/widescreen-hud/README.md](https://github.com/raulcorreia7/bof3-modpacks/blob/main/packs/widescreen-hud/README.md)
- **Catalog:** https://github.com/raulcorreia7/bof3-mods/blob/main/catalog.toml

#### How to reproduce

Open **Gameplay → Mods → Browse**, install **Widescreen UI & HUD**, and confirm it is enabled under **Gameplay → Mods**. It is enabled by default.

To rebuild from source, run `python3 build.py dist`, `python3 tests/test_packs.py dist`, and `python3 -m unittest discover -s tests`; copy `dist/widescreen-hud.zip` into `mods/`.

For manual installs, verify the archive byte count and SHA-256 above, copy the `.zip` (or legacy `.pk4`) into `mods/`, leave it packed, and enable it under **Gameplay → Mods**.

#### How to contribute

- Edit sources, schemas, and tests in [bof3-modpacks](https://github.com/raulcorreia7/bof3-modpacks) (`packs/widescreen-hud/`), following [CONTRIBUTING.md](../CONTRIBUTING.md).
- Update `catalog.toml`, archive assets, and SHA-256/byte counts in [bof3-mods](https://github.com/raulcorreia7/bof3-mods) together; run `make doctor`, `make validate`, `make check`, and `make release-check`.
- Visual changes need before/after media in [bof3-previews](https://github.com/raulcorreia7/bof3-previews), following its [CONTRIBUTING.md](https://github.com/raulcorreia7/bof3-previews/blob/main/CONTRIBUTING.md).
- Discuss changes in this pack's [GitHub Discussion](https://github.com/raulcorreia7/bof3-mods/discussions/29); link it, the preview, the reproduction steps, and your contribution notes in the pull request.

## Templates

Minimal starting points live in `examples/`. They are kept separate from official packs and have no official catalog discussion; use [bof3-modpacks issues](https://github.com/raulcorreia7/bof3-modpacks/issues) or the [bof3-mods Discussions](https://github.com/raulcorreia7/bof3-mods/discussions) for questions.

| Template | Id | What it shows | Docs |
| --- | --- | --- | --- |
| [Hello Toast](#example-hello-toast) | `hello-toast` | Starter Luau script mod that shows a toast notification when battle starts. | [examples/](../examples/hello-toast/) |
| [Clean Profile](#example-clean-profile) | `clean-profile` | Starter `schema_version = 1` display profile setting 2x resolution and sharp bilinear scaling. | [examples/](../examples/clean-profile/) |

<a name="example-hello-toast" id="example-hello-toast"></a>

### Hello Toast

Starter Luau script mod that shows a toast notification when battle starts.

Read [examples/README.md](../examples/README.md) for the files and install steps. Copy the template into your own mod folder, then contribute improvements through [bof3-modpacks](https://github.com/raulcorreia7/bof3-modpacks) following [CONTRIBUTING.md](../CONTRIBUTING.md).

<a name="example-clean-profile" id="example-clean-profile"></a>

### Clean Profile

Starter `schema_version = 1` display profile setting 2x resolution and sharp bilinear scaling.

Read [examples/README.md](../examples/README.md) for the files and install steps. Copy the template into your own mod folder, then contribute improvements through [bof3-modpacks](https://github.com/raulcorreia7/bof3-modpacks) following [CONTRIBUTING.md](../CONTRIBUTING.md).
