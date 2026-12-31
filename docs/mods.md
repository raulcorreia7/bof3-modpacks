# Mod packs: catalog, install, reproduction, and discussions

This repository holds the pack sources, build scripts, and Studio tooling; [bof3-mods](https://github.com/raulcorreia7/bof3-mods) publishes the official archives and `catalog.toml`. Each official pack in the catalog has a GitHub Discussion in [bof3-mods Discussions](https://github.com/raulcorreia7/bof3-mods/discussions). This guide lists every pack with its archive, preview, discussion, reproduction steps, and contribution path.

## Prerequisites and installation

1. Install BOF3 Enhanced from the [latest release](https://github.com/raulcorreia7/bof3-enhanced/releases/latest) and provide your own US PlayStation disc image (`SLUS-00422`). No retail game data is bundled. Classic does not load mod packs.
2. In-game: open **Gameplay → Mods → Browse** in Enhanced. It reads `catalog.toml` from [bof3-mods](https://github.com/raulcorreia7/bof3-mods) for one-click download, SHA-256 verification, and install.
3. Manual: download the `.pk4` from its release, verify its byte count and SHA-256, copy it into the `mods/` folder beside the Enhanced executable (or the per-user mods folder on Linux, Windows, and macOS), leave it packed, and enable it under **Gameplay → Mods**.
4. To update or remove a pack, disable it under **Gameplay → Mods**, close Enhanced, replace or delete the archive, and start Enhanced again.
5. From source for active packs, use Python 3.11 or newer from the repository root: `python3 build.py dist`, `python3 tests/test_packs.py dist`, and `python3 -m unittest discover -s tests`. See [building.md](building.md). `build.py` writes `languages.pk4`, `brightmaps.pk4`, and `widescreen-hud.pk4`.

## How to discuss and contribute

- Feedback, bugs, balance ideas, and migration questions belong in each pack's GitHub Discussion. The [bof3-mods Discussions](https://github.com/raulcorreia7/bof3-mods/discussions) list collects every official pack thread.
- Pack sources, schemas, and tests live here. Read [CONTRIBUTING.md](../CONTRIBUTING.md); keep pack output deterministic; run the build and test commands above, plus `make format-check` and `make lint` when available.
- Catalog entries, releases, and checksums live in [bof3-mods](https://github.com/raulcorreia7/bof3-mods). Update `catalog.toml` and release assets together; run `make doctor`, `make validate`, `make check`, and `make release-check`.
- Visual changes also need before/after previews and a PR in [bof3-previews](https://github.com/raulcorreia7/bof3-previews), following its [CONTRIBUTING.md](https://github.com/raulcorreia7/bof3-previews/blob/main/CONTRIBUTING.md).
- Pull requests for a pack include the preview link, its discussion link, steps to reproduce, and contribution notes. Engine-side feature changes go to [bof3-enhanced](https://github.com/raulcorreia7/bof3-enhanced).

For custom texture packs, follow the [companion generation and validation steps](artist-workflow.md#3-generate-companion-pbr-maps-and-a-pack).
Verify the original render keys and split texture archives above 1,000 entries or 64 MiB.

## Pack index

| Pack | Id | Category | Status | Preview | Discussion |
| --- | --- | --- | --- | --- | --- |
| [Battle Chain](#mod-battle-chain) | `battle-chain` | gameplay | Retired from source | No dedicated preview track yet; browse the [preview gallery](https://raulcorreia7.github.io/bof3-previews/). | [#17](https://github.com/raulcorreia7/bof3-mods/discussions/17) |
| [Brightmaps](#mod-brightmaps) | `brightmaps` | brightmaps | Active | [Radiance Bleed Fix](https://raulcorreia7.github.io/bof3-previews/?project=enhanced&track=radiance-bleed) | [#18](https://github.com/raulcorreia7/bof3-mods/discussions/18) |
| [Elite Affixes](#mod-elite-affixes) | `elite-affixes` | gameplay | Retired from source | No dedicated preview track yet; browse the [preview gallery](https://raulcorreia7.github.io/bof3-previews/). | [#19](https://github.com/raulcorreia7/bof3-mods/discussions/19) |
| [Field Triage](#mod-field-triage) | `field-triage` | gameplay | Retired from source | No dedicated preview track yet; browse the [preview gallery](https://raulcorreia7.github.io/bof3-previews/). | [#20](https://github.com/raulcorreia7/bof3-mods/discussions/20) |
| [Languages](#mod-languages) | `languages` | language | Active | [Modern Font & UI](https://raulcorreia7.github.io/bof3-previews/?project=enhanced&track=modern-font) | [#21](https://github.com/raulcorreia7/bof3-mods/discussions/21) |
| [Master Guard](#mod-master-guard) | `master-guard` | gameplay | Retired from source | No dedicated preview track yet; browse the [preview gallery](https://raulcorreia7.github.io/bof3-previews/). | [#22](https://github.com/raulcorreia7/bof3-mods/discussions/22) |
| [Modern Atmosphere](#mod-modern-atmosphere) | `modern-atmosphere` | atmosphere | Retired from source | No dedicated preview track yet; browse the [preview gallery](https://raulcorreia7.github.io/bof3-previews/). | [#23](https://github.com/raulcorreia7/bof3-mods/discussions/23) |
| [Opening Movie 60fps](#mod-opening-60fps) | `opening-60fps` | movie | Active movie pack | [Preview gallery](https://raulcorreia7.github.io/bof3-previews/) | [#24](https://github.com/raulcorreia7/bof3-mods/discussions/24) |
| [Second Wind](#mod-second-wind) | `second-wind` | gameplay | Retired from source | No dedicated preview track yet; browse the [preview gallery](https://raulcorreia7.github.io/bof3-previews/). | [#25](https://github.com/raulcorreia7/bof3-mods/discussions/25) |
| [Seeded Remix](#mod-seeded-remix) | `seeded-remix` | gameplay | Retired from source | No dedicated preview track yet; browse the [preview gallery](https://raulcorreia7.github.io/bof3-previews/). | [#26](https://github.com/raulcorreia7/bof3-mods/discussions/26) |
| [Shared Training](#mod-shared-training) | `shared-training` | gameplay | Retired from source | No dedicated preview track yet; browse the [preview gallery](https://raulcorreia7.github.io/bof3-previews/). | [#27](https://github.com/raulcorreia7/bof3-mods/discussions/27) |
| [Tactical Hard Mode](#mod-tactical-hard) | `tactical-hard` | gameplay | Retired from source | No dedicated preview track yet; browse the [preview gallery](https://raulcorreia7.github.io/bof3-previews/). | [#28](https://github.com/raulcorreia7/bof3-mods/discussions/28) |
| [Widescreen UI & HUD](#mod-widescreen-hud) | `widescreen-hud` | ui | Active | [Mods Manager UI](https://raulcorreia7.github.io/bof3-previews/?project=enhanced&track=mods-ui) | [#29](https://github.com/raulcorreia7/bof3-mods/discussions/29) |

The current `bof3-mods` catalog also lists packs that are retired from this repository's sources; the status column and the notes below record whether a pack is built here or kept only as a published archive.

## Official packs

<a name="mod-battle-chain" id="mod-battle-chain"></a>

### Battle Chain

Build a 1.0x-1.5x battle win chain (resets on flee/defeat/rest) with PRD pity ramps for drops, steals, and Examine.

- **Pack id:** `battle-chain`
- **Category:** gameplay
- **Version:** 1.0.0
- **Status:** Published archive; retired from bof3-modpacks 0.6.0 as a redundant Luau script pack.
- **Archive:** [`battle-chain.pk4`](https://github.com/raulcorreia7/bof3-mods/releases/download/v0.4.0/battle-chain.pk4) (1785 bytes, SHA-256 `2723c0f81adc71764b14fdb8c41685221047402c964b878199da2e35dc72d4ad`)
- **Default enabled:** no
- **Preview:** No dedicated preview track yet; browse the [preview gallery](https://raulcorreia7.github.io/bof3-previews/).
- **Discussion:** [#17](https://github.com/raulcorreia7/bof3-mods/discussions/17)
- **Pack docs:** [CHANGELOG.md](https://github.com/raulcorreia7/bof3-modpacks/blob/main/CHANGELOG.md)
- **Catalog:** https://github.com/raulcorreia7/bof3-mods/blob/main/catalog.toml

#### How to reproduce

The v0.4.0 archive remains published for older builds. It is retired from the current bof3-modpacks sources; see the [changelog](https://github.com/raulcorreia7/bof3-modpacks/blob/main/CHANGELOG.md) and the [pack docs](https://github.com/raulcorreia7/bof3-modpacks/blob/main/CHANGELOG.md).

1. Verify the archive byte count and SHA-256 above, then copy the `.pk4` into your `mods/` folder and enable it under **Gameplay → Mods** in an Enhanced build that supports the pack.
2. For native replacements, use the current BOF3 Enhanced build; the gameplay or atmosphere behavior described above is built in where the changelog says so.

#### How to contribute

- Retired packs are not rebuilt from source. Open an issue or pull request in [bof3-modpacks](https://github.com/raulcorreia7/bof3-modpacks) for a docs fix or a native replacement proposal, following [CONTRIBUTING.md](../CONTRIBUTING.md).
- Discuss changes in this pack's [GitHub Discussion](https://github.com/raulcorreia7/bof3-mods/discussions/17); link it, the preview, the reproduction steps, and your contribution notes in the pull request.

<a name="mod-brightmaps" id="mod-brightmaps"></a>

### Brightmaps

Declarative spectral brightmap rules and legacy-to-modern lighting mappings.

- **Pack id:** `brightmaps`
- **Category:** brightmaps
- **Version:** 1.0.0
- **Status:** Active and default enabled; built from `packs/brightmaps/` in bof3-modpacks.
- **Archive:** [`brightmaps.pk4`](https://github.com/raulcorreia7/bof3-mods/releases/download/v0.4.0/brightmaps.pk4) (15764 bytes, SHA-256 `731d95813ad3338c1ee0ee80df9d808b48540a121d15bca37f1b2044fbbe2b78`)
- **Default enabled:** yes
- **Preview:** [Radiance Bleed Fix](https://raulcorreia7.github.io/bof3-previews/?project=enhanced&track=radiance-bleed)
- **Discussion:** [#18](https://github.com/raulcorreia7/bof3-mods/discussions/18)
- **Pack docs:** [packs/brightmaps/README.md](https://github.com/raulcorreia7/bof3-modpacks/blob/main/packs/brightmaps/README.md)
- **Catalog:** https://github.com/raulcorreia7/bof3-mods/blob/main/catalog.toml

#### How to reproduce

Open **Gameplay → Mods → Browse**, install **Brightmaps**, and confirm it is enabled under **Gameplay → Mods**. It is enabled by default.

To rebuild from source, run `python3 build.py dist`, `python3 tests/test_packs.py dist`, and `python3 -m unittest discover -s tests`; copy `dist/brightmaps.pk4` into `mods/`.

For manual installs, verify the archive byte count and SHA-256 above, copy the `.pk4` into `mods/`, leave it packed, and enable it under **Gameplay → Mods**.

#### How to contribute

- Edit sources, schemas, and tests in [bof3-modpacks](https://github.com/raulcorreia7/bof3-modpacks) (`packs/brightmaps/`), following [CONTRIBUTING.md](../CONTRIBUTING.md).
- Update `catalog.toml`, archive assets, and SHA-256/byte counts in [bof3-mods](https://github.com/raulcorreia7/bof3-mods) together; run `make doctor`, `make validate`, `make check`, and `make release-check`.
- Visual changes need before/after media in [bof3-previews](https://github.com/raulcorreia7/bof3-previews), following its [CONTRIBUTING.md](https://github.com/raulcorreia7/bof3-previews/blob/main/CONTRIBUTING.md).
- Discuss changes in this pack's [GitHub Discussion](https://github.com/raulcorreia7/bof3-mods/discussions/18); link it, the preview, the reproduction steps, and your contribution notes in the pull request.

<a name="mod-elite-affixes" id="mod-elite-affixes"></a>

### Elite Affixes

12% of non-boss random battles promote one foe into a readable 1-affix Elite with EX-safe stats and bonus loot.

- **Pack id:** `elite-affixes`
- **Category:** gameplay
- **Version:** 1.0.0
- **Status:** Published archive; retired from bof3-modpacks 0.6.0 as a redundant Luau script pack.
- **Archive:** [`elite-affixes.pk4`](https://github.com/raulcorreia7/bof3-mods/releases/download/v0.4.0/elite-affixes.pk4) (2815 bytes, SHA-256 `4cbaa1f30888be71c48c5e4beafe94a2d917b667af8f70613d23b1d11e4ed7db`)
- **Default enabled:** no
- **Preview:** No dedicated preview track yet; browse the [preview gallery](https://raulcorreia7.github.io/bof3-previews/).
- **Discussion:** [#19](https://github.com/raulcorreia7/bof3-mods/discussions/19)
- **Pack docs:** [CHANGELOG.md](https://github.com/raulcorreia7/bof3-modpacks/blob/main/CHANGELOG.md)
- **Catalog:** https://github.com/raulcorreia7/bof3-mods/blob/main/catalog.toml

#### How to reproduce

The v0.4.0 archive remains published for older builds. It is retired from the current bof3-modpacks sources; see the [changelog](https://github.com/raulcorreia7/bof3-modpacks/blob/main/CHANGELOG.md) and the [pack docs](https://github.com/raulcorreia7/bof3-modpacks/blob/main/CHANGELOG.md).

1. Verify the archive byte count and SHA-256 above, then copy the `.pk4` into your `mods/` folder and enable it under **Gameplay → Mods** in an Enhanced build that supports the pack.
2. For native replacements, use the current BOF3 Enhanced build; the gameplay or atmosphere behavior described above is built in where the changelog says so.

#### How to contribute

- Retired packs are not rebuilt from source. Open an issue or pull request in [bof3-modpacks](https://github.com/raulcorreia7/bof3-modpacks) for a docs fix or a native replacement proposal, following [CONTRIBUTING.md](../CONTRIBUTING.md).
- Discuss changes in this pack's [GitHub Discussion](https://github.com/raulcorreia7/bof3-mods/discussions/19); link it, the preview, the reproduction steps, and your contribution notes in the pull request.

<a name="mod-field-triage" id="mod-field-triage"></a>

### Field Triage

Recover HP and AP after hard fights, or receive a healing item when half the party is wounded.

- **Pack id:** `field-triage`
- **Category:** gameplay
- **Version:** 1.0.0
- **Status:** Published archive; retired from bof3-modpacks 0.6.0, with the gameplay behavior built natively into Enhanced.
- **Archive:** [`field-triage.pk4`](https://github.com/raulcorreia7/bof3-mods/releases/download/v0.4.0/field-triage.pk4) (1147 bytes, SHA-256 `c355ee0aa152db31ade0583cebfc7cf900eb76c0606cd83ac1d578800abc65f1`)
- **Default enabled:** no
- **Preview:** No dedicated preview track yet; browse the [preview gallery](https://raulcorreia7.github.io/bof3-previews/).
- **Discussion:** [#20](https://github.com/raulcorreia7/bof3-mods/discussions/20)
- **Pack docs:** [CHANGELOG.md](https://github.com/raulcorreia7/bof3-modpacks/blob/main/CHANGELOG.md)
- **Catalog:** https://github.com/raulcorreia7/bof3-mods/blob/main/catalog.toml

#### How to reproduce

The v0.4.0 archive remains published for older builds. It is retired from the current bof3-modpacks sources; see the [changelog](https://github.com/raulcorreia7/bof3-modpacks/blob/main/CHANGELOG.md) and the [pack docs](https://github.com/raulcorreia7/bof3-modpacks/blob/main/CHANGELOG.md).

1. Verify the archive byte count and SHA-256 above, then copy the `.pk4` into your `mods/` folder and enable it under **Gameplay → Mods** in an Enhanced build that supports the pack.
2. For native replacements, use the current BOF3 Enhanced build; the gameplay or atmosphere behavior described above is built in where the changelog says so.

#### How to contribute

- Retired packs are not rebuilt from source. Open an issue or pull request in [bof3-modpacks](https://github.com/raulcorreia7/bof3-modpacks) for a docs fix or a native replacement proposal, following [CONTRIBUTING.md](../CONTRIBUTING.md).
- Discuss changes in this pack's [GitHub Discussion](https://github.com/raulcorreia7/bof3-mods/discussions/20); link it, the preview, the reproduction steps, and your contribution notes in the pull request.

<a name="mod-languages" id="mod-languages"></a>

### Languages

Menu and game text in 13 languages: English, Brazilian and European Portuguese, German, French, Italian, Spanish, Russian, Polish, Japanese, Simplified and Traditional Chinese, and Korean.

- **Pack id:** `languages`
- **Category:** language
- **Version:** 1.0.0
- **Status:** Active and bundled with Enhanced; built from `locales/` in bof3-modpacks.
- **Archive:** [`languages.pk4`](https://github.com/raulcorreia7/bof3-mods/releases/download/v0.4.0/languages.pk4) (322609 bytes, SHA-256 `0a9d11f3432ed43266eda75208e15f757711d62c1c6e250248d27aff435de663`)
- **Default enabled:** no
- **Preview:** [Modern Font & UI](https://raulcorreia7.github.io/bof3-previews/?project=enhanced&track=modern-font)
- **Discussion:** [#21](https://github.com/raulcorreia7/bof3-mods/discussions/21)
- **Pack docs:** [locales/README.md](https://github.com/raulcorreia7/bof3-modpacks/blob/main/locales/README.md)
- **Catalog:** https://github.com/raulcorreia7/bof3-mods/blob/main/catalog.toml

#### How to reproduce

Enhanced bundles `languages/languages.pk4`. Choose a language under **Gameplay → Language**. For older builds, install the catalog archive and select the language there.

To rebuild from source, run `python3 build.py dist`, `python3 tests/test_packs.py dist`, and `python3 -m unittest discover -s tests`; copy `dist/languages.pk4` into `mods/`.

For manual installs, verify the archive byte count and SHA-256 above, copy the `.pk4` into `mods/`, leave it packed, and enable it under **Gameplay → Mods**.

#### How to contribute

- Edit sources, schemas, and tests in [bof3-modpacks](https://github.com/raulcorreia7/bof3-modpacks) (`locales/`), following [CONTRIBUTING.md](../CONTRIBUTING.md).
- Update `catalog.toml`, archive assets, and SHA-256/byte counts in [bof3-mods](https://github.com/raulcorreia7/bof3-mods) together; run `make doctor`, `make validate`, `make check`, and `make release-check`.
- Visual changes need before/after media in [bof3-previews](https://github.com/raulcorreia7/bof3-previews), following its [CONTRIBUTING.md](https://github.com/raulcorreia7/bof3-previews/blob/main/CONTRIBUTING.md).
- Discuss changes in this pack's [GitHub Discussion](https://github.com/raulcorreia7/bof3-mods/discussions/21); link it, the preview, the reproduction steps, and your contribution notes in the pull request.

<a name="mod-master-guard" id="mod-master-guard"></a>

### Master Guard

Protect Master level-up stat gains, speed Master lessons, learn all ready skills at once, and improve Examine odds.

- **Pack id:** `master-guard`
- **Category:** gameplay
- **Version:** 1.0.0
- **Status:** Published archive; retired from bof3-modpacks 0.6.0, with the gameplay behavior built natively into Enhanced.
- **Archive:** [`master-guard.pk4`](https://github.com/raulcorreia7/bof3-mods/releases/download/v0.4.0/master-guard.pk4) (1631 bytes, SHA-256 `3dc527c21efeedc9f841da72333ed8b505c2ae123a24f5423187b58390c417c7`)
- **Default enabled:** no
- **Preview:** No dedicated preview track yet; browse the [preview gallery](https://raulcorreia7.github.io/bof3-previews/).
- **Discussion:** [#22](https://github.com/raulcorreia7/bof3-mods/discussions/22)
- **Pack docs:** [CHANGELOG.md](https://github.com/raulcorreia7/bof3-modpacks/blob/main/CHANGELOG.md)
- **Catalog:** https://github.com/raulcorreia7/bof3-mods/blob/main/catalog.toml

#### How to reproduce

The v0.4.0 archive remains published for older builds. It is retired from the current bof3-modpacks sources; see the [changelog](https://github.com/raulcorreia7/bof3-modpacks/blob/main/CHANGELOG.md) and the [pack docs](https://github.com/raulcorreia7/bof3-modpacks/blob/main/CHANGELOG.md).

1. Verify the archive byte count and SHA-256 above, then copy the `.pk4` into your `mods/` folder and enable it under **Gameplay → Mods** in an Enhanced build that supports the pack.
2. For native replacements, use the current BOF3 Enhanced build; the gameplay or atmosphere behavior described above is built in where the changelog says so.

#### How to contribute

- Retired packs are not rebuilt from source. Open an issue or pull request in [bof3-modpacks](https://github.com/raulcorreia7/bof3-modpacks) for a docs fix or a native replacement proposal, following [CONTRIBUTING.md](../CONTRIBUTING.md).
- Discuss changes in this pack's [GitHub Discussion](https://github.com/raulcorreia7/bof3-mods/discussions/22); link it, the preview, the reproduction steps, and your contribution notes in the pull request.

<a name="mod-modern-atmosphere" id="mod-modern-atmosphere"></a>

### Modern Atmosphere

Data-driven lighting, weather, and particle presets for seven iconic areas.

- **Pack id:** `modern-atmosphere`
- **Category:** atmosphere
- **Version:** 1.0.0
- **Status:** Published archive; retired from bof3-modpacks 0.6.0, with the area atmosphere presets built natively into Enhanced.
- **Archive:** [`modern-atmosphere.pk4`](https://github.com/raulcorreia7/bof3-mods/releases/download/v0.4.0/modern-atmosphere.pk4) (4440 bytes, SHA-256 `77bf39abfbb2736eb88264ce78f2af65510b36bfabbfd7173e785e448182b95c`)
- **Default enabled:** no
- **Preview:** No dedicated preview track yet; browse the [preview gallery](https://raulcorreia7.github.io/bof3-previews/).
- **Discussion:** [#23](https://github.com/raulcorreia7/bof3-mods/discussions/23)
- **Pack docs:** [CHANGELOG.md](https://github.com/raulcorreia7/bof3-modpacks/blob/main/CHANGELOG.md)
- **Catalog:** https://github.com/raulcorreia7/bof3-mods/blob/main/catalog.toml

#### How to reproduce

The v0.4.0 archive remains published for older builds. It is retired from the current bof3-modpacks sources; see the [changelog](https://github.com/raulcorreia7/bof3-modpacks/blob/main/CHANGELOG.md) and the [pack docs](https://github.com/raulcorreia7/bof3-modpacks/blob/main/CHANGELOG.md).

1. Verify the archive byte count and SHA-256 above, then copy the `.pk4` into your `mods/` folder and enable it under **Gameplay → Mods** in an Enhanced build that supports the pack.
2. For native replacements, use the current BOF3 Enhanced build; the gameplay or atmosphere behavior described above is built in where the changelog says so.

#### How to contribute

- Retired packs are not rebuilt from source. Open an issue or pull request in [bof3-modpacks](https://github.com/raulcorreia7/bof3-modpacks) for a docs fix or a native replacement proposal, following [CONTRIBUTING.md](../CONTRIBUTING.md).
- Discuss changes in this pack's [GitHub Discussion](https://github.com/raulcorreia7/bof3-mods/discussions/23); link it, the preview, the reproduction steps, and your contribution notes in the pull request.

<a name="mod-opening-60fps" id="mod-opening-60fps"></a>

### Opening Movie 60fps

Optional 60fps 1080p MPEG-1 opening movie pack.

- **Pack id:** `opening-60fps`
- **Category:** movie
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

For manual installs, verify the archive byte count and SHA-256 above, copy the `.pk4` into `mods/`, leave it packed, and enable it under **Gameplay → Mods**.

#### How to contribute

- Edit sources, schemas, and tests in [bof3-modpacks](https://github.com/raulcorreia7/bof3-modpacks) (`docs/`), following [CONTRIBUTING.md](../CONTRIBUTING.md).
- Update `catalog.toml`, archive assets, and SHA-256/byte counts in [bof3-mods](https://github.com/raulcorreia7/bof3-mods) together; run `make doctor`, `make validate`, `make check`, and `make release-check`.
- Visual changes need before/after media in [bof3-previews](https://github.com/raulcorreia7/bof3-previews), following its [CONTRIBUTING.md](https://github.com/raulcorreia7/bof3-previews/blob/main/CONTRIBUTING.md).
- Discuss changes in this pack's [GitHub Discussion](https://github.com/raulcorreia7/bof3-mods/discussions/24); link it, the preview, the reproduction steps, and your contribution notes in the pull request.

<a name="mod-second-wind" id="mod-second-wind"></a>

### Second Wind

Restore party HP and AP after victory, with a chance of a consumable on clean quick wins.

- **Pack id:** `second-wind`
- **Category:** gameplay
- **Version:** 1.0.0
- **Status:** Published archive; retired from bof3-modpacks 0.6.0, with the gameplay behavior built natively into Enhanced.
- **Archive:** [`second-wind.pk4`](https://github.com/raulcorreia7/bof3-mods/releases/download/v0.4.0/second-wind.pk4) (1070 bytes, SHA-256 `c4e925e6effb7be7901d606ab8c508e3e66ec8104438cd054bdfc1fe22c404eb`)
- **Default enabled:** no
- **Preview:** No dedicated preview track yet; browse the [preview gallery](https://raulcorreia7.github.io/bof3-previews/).
- **Discussion:** [#25](https://github.com/raulcorreia7/bof3-mods/discussions/25)
- **Pack docs:** [CHANGELOG.md](https://github.com/raulcorreia7/bof3-modpacks/blob/main/CHANGELOG.md)
- **Catalog:** https://github.com/raulcorreia7/bof3-mods/blob/main/catalog.toml

#### How to reproduce

The v0.4.0 archive remains published for older builds. It is retired from the current bof3-modpacks sources; see the [changelog](https://github.com/raulcorreia7/bof3-modpacks/blob/main/CHANGELOG.md) and the [pack docs](https://github.com/raulcorreia7/bof3-modpacks/blob/main/CHANGELOG.md).

1. Verify the archive byte count and SHA-256 above, then copy the `.pk4` into your `mods/` folder and enable it under **Gameplay → Mods** in an Enhanced build that supports the pack.
2. For native replacements, use the current BOF3 Enhanced build; the gameplay or atmosphere behavior described above is built in where the changelog says so.

#### How to contribute

- Retired packs are not rebuilt from source. Open an issue or pull request in [bof3-modpacks](https://github.com/raulcorreia7/bof3-modpacks) for a docs fix or a native replacement proposal, following [CONTRIBUTING.md](../CONTRIBUTING.md).
- Discuss changes in this pack's [GitHub Discussion](https://github.com/raulcorreia7/bof3-mods/discussions/25); link it, the preview, the reproduction steps, and your contribution notes in the pull request.

<a name="mod-seeded-remix" id="mod-seeded-remix"></a>

### Seeded Remix

Seeded area omens, deterministic shop price swings, and expanded 200-item stacks for fresh replay runs.

- **Pack id:** `seeded-remix`
- **Category:** gameplay
- **Version:** 1.1.0
- **Status:** Published archive; retired from bof3-modpacks 0.6.0 as a redundant Luau script pack.
- **Archive:** [`seeded-remix.pk4`](https://github.com/raulcorreia7/bof3-mods/releases/download/v0.4.0/seeded-remix.pk4) (2790 bytes, SHA-256 `dea0754c202948652624e9c3add5b35f85c3eec0877e59f0ac5fc6689f1c02c9`)
- **Default enabled:** no
- **Preview:** No dedicated preview track yet; browse the [preview gallery](https://raulcorreia7.github.io/bof3-previews/).
- **Discussion:** [#26](https://github.com/raulcorreia7/bof3-mods/discussions/26)
- **Pack docs:** [CHANGELOG.md](https://github.com/raulcorreia7/bof3-modpacks/blob/main/CHANGELOG.md)
- **Catalog:** https://github.com/raulcorreia7/bof3-mods/blob/main/catalog.toml

#### How to reproduce

The v0.4.0 archive remains published for older builds. It is retired from the current bof3-modpacks sources; see the [changelog](https://github.com/raulcorreia7/bof3-modpacks/blob/main/CHANGELOG.md) and the [pack docs](https://github.com/raulcorreia7/bof3-modpacks/blob/main/CHANGELOG.md).

1. Verify the archive byte count and SHA-256 above, then copy the `.pk4` into your `mods/` folder and enable it under **Gameplay → Mods** in an Enhanced build that supports the pack.
2. For native replacements, use the current BOF3 Enhanced build; the gameplay or atmosphere behavior described above is built in where the changelog says so.

#### How to contribute

- Retired packs are not rebuilt from source. Open an issue or pull request in [bof3-modpacks](https://github.com/raulcorreia7/bof3-modpacks) for a docs fix or a native replacement proposal, following [CONTRIBUTING.md](../CONTRIBUTING.md).
- Discuss changes in this pack's [GitHub Discussion](https://github.com/raulcorreia7/bof3-mods/discussions/26); link it, the preview, the reproduction steps, and your contribution notes in the pull request.

<a name="mod-shared-training" id="mod-shared-training"></a>

### Shared Training

Give every surviving party member a solo winner's share of battle EXP.

- **Pack id:** `shared-training`
- **Category:** gameplay
- **Version:** 1.0.0
- **Status:** Published archive; retired from bof3-modpacks 0.6.0, with the gameplay behavior built natively into Enhanced.
- **Archive:** [`shared-training.pk4`](https://github.com/raulcorreia7/bof3-mods/releases/download/v0.4.0/shared-training.pk4) (788 bytes, SHA-256 `4fdf0d1c5382583322fce0f03eaf2a9619ece500e4d1dfe7756f59e8976a14b1`)
- **Default enabled:** no
- **Preview:** No dedicated preview track yet; browse the [preview gallery](https://raulcorreia7.github.io/bof3-previews/).
- **Discussion:** [#27](https://github.com/raulcorreia7/bof3-mods/discussions/27)
- **Pack docs:** [CHANGELOG.md](https://github.com/raulcorreia7/bof3-modpacks/blob/main/CHANGELOG.md)
- **Catalog:** https://github.com/raulcorreia7/bof3-mods/blob/main/catalog.toml

#### How to reproduce

The v0.4.0 archive remains published for older builds. It is retired from the current bof3-modpacks sources; see the [changelog](https://github.com/raulcorreia7/bof3-modpacks/blob/main/CHANGELOG.md) and the [pack docs](https://github.com/raulcorreia7/bof3-modpacks/blob/main/CHANGELOG.md).

1. Verify the archive byte count and SHA-256 above, then copy the `.pk4` into your `mods/` folder and enable it under **Gameplay → Mods** in an Enhanced build that supports the pack.
2. For native replacements, use the current BOF3 Enhanced build; the gameplay or atmosphere behavior described above is built in where the changelog says so.

#### How to contribute

- Retired packs are not rebuilt from source. Open an issue or pull request in [bof3-modpacks](https://github.com/raulcorreia7/bof3-modpacks) for a docs fix or a native replacement proposal, following [CONTRIBUTING.md](../CONTRIBUTING.md).
- Discuss changes in this pack's [GitHub Discussion](https://github.com/raulcorreia7/bof3-mods/discussions/27); link it, the preview, the reproduction steps, and your contribution notes in the pull request.

<a name="mod-tactical-hard" id="mod-tactical-hard"></a>

### Tactical Hard Mode

Tougher foes, higher damage caps, sharper enemy strikes, stronger Reprisal counters, and bonus tactical victory loot.

- **Pack id:** `tactical-hard`
- **Category:** gameplay
- **Version:** 1.0.0
- **Status:** Published archive; retired from bof3-modpacks 0.6.0, with the gameplay behavior built natively into Enhanced.
- **Archive:** [`tactical-hard.pk4`](https://github.com/raulcorreia7/bof3-mods/releases/download/v0.4.0/tactical-hard.pk4) (2129 bytes, SHA-256 `b13cdea380b109aee9d3a0216630939d28efc9a2bc37b0064370affaa8eefdf6`)
- **Default enabled:** no
- **Preview:** No dedicated preview track yet; browse the [preview gallery](https://raulcorreia7.github.io/bof3-previews/).
- **Discussion:** [#28](https://github.com/raulcorreia7/bof3-mods/discussions/28)
- **Pack docs:** [CHANGELOG.md](https://github.com/raulcorreia7/bof3-modpacks/blob/main/CHANGELOG.md)
- **Catalog:** https://github.com/raulcorreia7/bof3-mods/blob/main/catalog.toml

#### How to reproduce

The v0.4.0 archive remains published for older builds. It is retired from the current bof3-modpacks sources; see the [changelog](https://github.com/raulcorreia7/bof3-modpacks/blob/main/CHANGELOG.md) and the [pack docs](https://github.com/raulcorreia7/bof3-modpacks/blob/main/CHANGELOG.md).

1. Verify the archive byte count and SHA-256 above, then copy the `.pk4` into your `mods/` folder and enable it under **Gameplay → Mods** in an Enhanced build that supports the pack.
2. For native replacements, use the current BOF3 Enhanced build; the gameplay or atmosphere behavior described above is built in where the changelog says so.

#### How to contribute

- Retired packs are not rebuilt from source. Open an issue or pull request in [bof3-modpacks](https://github.com/raulcorreia7/bof3-modpacks) for a docs fix or a native replacement proposal, following [CONTRIBUTING.md](../CONTRIBUTING.md).
- Discuss changes in this pack's [GitHub Discussion](https://github.com/raulcorreia7/bof3-mods/discussions/28); link it, the preview, the reproduction steps, and your contribution notes in the pull request.

<a name="mod-widescreen-hud" id="mod-widescreen-hud"></a>

### Widescreen UI & HUD

Aspect-aware Hor+ HUD layouts, azure and gold 9-slice UI skins, and safe zones.

- **Pack id:** `widescreen-hud`
- **Category:** ui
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

To rebuild from source, run `python3 build.py dist`, `python3 tests/test_packs.py dist`, and `python3 -m unittest discover -s tests`; copy `dist/widescreen-hud.pk4` into `mods/`.

For manual installs, verify the archive byte count and SHA-256 above, copy the `.pk4` into `mods/`, leave it packed, and enable it under **Gameplay → Mods**.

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

Read [examples/README.md](../examples/hello-toast/README.md) for the files and install steps. Copy the template into your own mod folder, then contribute improvements through [bof3-modpacks](https://github.com/raulcorreia7/bof3-modpacks) following [CONTRIBUTING.md](../CONTRIBUTING.md).

<a name="example-clean-profile" id="example-clean-profile"></a>

### Clean Profile

Starter `schema_version = 1` display profile setting 2x resolution and sharp bilinear scaling.

Read [examples/README.md](../examples/clean-profile/README.md) for the files and install steps. Copy the template into your own mod folder, then contribute improvements through [bof3-modpacks](https://github.com/raulcorreia7/bof3-modpacks) following [CONTRIBUTING.md](../CONTRIBUTING.md).
