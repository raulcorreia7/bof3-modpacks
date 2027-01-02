# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/), and this project
adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.7.0] - 2027-01-02

### Added

- **Modding & Packs**
  - Wrote bounded selectable texture `.zip` sets with deterministic manifests in `texture_pack.py`
    and added composable pack metadata, crystal glow rules, and collision testing.
  - Added asset-class PBR companion bindings, terrain pairs, model tangent verification, and
    `modernize_assets.py --check` to preserve Enhanced render keys, isolate UI, export sprite
    coverage, and verify generated outputs and archive contents.
- **Localization & Text**
  - Expanded all 13 clean-room language catalogs to 1,218 interface strings (including battle
    commands, camp menus, system tab, play groups, category hints, and scene presets) alongside 758
    game-data entries each, and regenerated the six bundled bitmap fallback fonts with CJK
    punctuation glyphs.

### Changed

- **Modding & Packs**
  - Migrated pack producers to `.zip` primary output (`languages.zip`, `brightmaps.zip`, and
    `widescreen-hud.zip`) with legacy `.pk4` read compatibility only, and upscaled
    `packs/widescreen-hud` skins 4x.
  - Kept passive Chrysm zero-emission and hue-locked Dragon Genes in `packs/brightmaps`.
- **Tooling & Hygiene**
  - Refactored pack builders and tools to `ruff` C901 complexity `<= 15` with frozen dataclasses and
    SPDX `LicenseRef-MITNC-1.0` headers while keeping `make check` on Python 3.11+ stdlib only.
  - Parallelized tests and linters with an mtime build-stamp fast path and moved pack verification
    CI to GitHub-hosted Ubuntu.
  - Rewrote the `README.md` quick start around the three `.zip` packs, fixed the macOS install
    block, fixed broken example template links, and simplified `AGENTS.md` and docs prose.

### Removed

- **Studio & Wrappers**
  - Retired the embedded Studio editor (`studio/`) and redundant wrappers (`serve.py`,
    `run_tests.py`, and `justfile`) so pack tooling stays self-contained.

## [0.6.1] - 2026-12-23

### Changed

- **Documentation & Hygiene**
  - Replaced legacy workspace path and environment variable names across `docs/`, `studio/`, and
    tests with `~/bof3-tools` and `BOF3_MODPACKS_ROOT`.

### Fixed

- **Localization & Text**
  - Replaced em dashes with colons in the Russian `setting.video.aspect.help` description.

## [0.6.0] - 2026-12-23

### Added

- **Localization & Text**
  - Added 7 UI keys across all 13 locales (487 to 494 UI keys per locale) covering
    `setting.cheats.party_change_anywhere.choice.{off,joined,all}`, `group.party_progression`, and
    `party_editor.slot.{1,2,3}`, and aligned English `setting.cheats.party_change_anywhere.label` to
    `Party Change Anywhere`.
  - Regenerated `.hex` bitmap fallback fonts for Japanese, Simplified Chinese, and Traditional
    Chinese.

### Changed

- **Modding & Packs**
  - Rewrote `packs/widescreen-hud/hud_layout.toml` to match `WidescreenHUDLayout::ParseTOML`
    (`schema = 1`, `[defaults]`, and `[profiles."4:3"]` through `[profiles."32:9"]`).
  - Rewrote `packs/widescreen-hud/theme.toml` to match `ParseSchema1Theme` (`schema = 1`, Azure
    Brass Classic integer `0xRRGGBB` palette under `[ui]`, `[tokens]`, `[tones]`, and `[textures]`
    pointing to the deterministic 9-slice RGBA PNG skins).
  - Updated `build.py`, `.github/workflows/packs.yml`, `Makefile`, `justfile`, `README.md`, and
    docs to ship and verify the 3 clean declarative packs (`languages.pk4`, `brightmaps.pk4`, and
    `widescreen-hud.pk4`).
  - Removed the private toolkit mention from `docs/faithful.md` and replaced numeric range en
    dashes with ASCII hyphens in seven docs files.

### Removed

- **Modding & Packs**
  - Retired the redundant Luau script packs (`packs/battle-chain`, `packs/elite-affixes`,
    `packs/seeded-remix`) and their superseded test suites (`tests/test_gameplay.py`,
    `tests/test_feedback.py`).
  - Retired the standalone `remaster/` kit (`remaster.py`, `docs/remaster.md`,
    `tests/test_remaster.py`, and `--remaster` / `remaster.zip` build paths).

## [0.5.0] - 2026-12-23

### Added

- **Localization & Text**
  - Expanded all 13 bundled locale packs (`en`, `pt-PT`, `pt-BR`, `es-ES`, `fr-FR`, `de-DE`,
    `it-IT`, `pl-PL`, `ru-RU`, `ja-JP`, `ko-KR`, `zh-CN`, `zh-TW`) from 397 to 487 UI keys, covering
    area atmospheres, Overdrive scaling, enemy pack scaling, boss scaling modes, touch control
    auto-dimming, scaling curves, update menu labels, pixel art smoothing, character micro FX,
    transition polish, reactive world lighting, Eye Candy and Yoshikawa rendering options, Sound DSP
    and Feedback presets, impact audio ducking, change party anywhere, debug no-clip, preset summary
    pills, and the Master Build Advisor codex entry.
  - Added `assets/game_data.toml` (758 entries across characters, masters, areas, vital items,
    items, weapons, armor, accessories, and abilities) for all 13 locales, bringing each language to
    1,245 entries while keeping story dialogue user-imported.
  - Regenerated `.hex` bitmap fallback fonts across UI and game catalogs for Japanese, Simplified
    Chinese, Korean, Traditional Chinese, Russian, and Polish.
  - Added a pure-stdlib localization coverage chart at `docs/assets/localization_coverage.svg`.
- **Modding & Packs**
  - Added a starter `locales/game_terms.toml` template for colloquial full-game translations and
    updated `locales/README.md` with the local import workflow for user-supplied regional discs or
    PC releases without bundling copyrighted text.

### Changed

- **Localization & Text**
  - Updated `action.language.help` and polished scaling curve help text across all 13 locales so
    players see that switching language translates both menus and in-game tables.
- **Modding & Packs**
  - Updated `build.py`, `tests/test_locales.py`, and `tests/test_packs.py` to bundle and validate
    `assets/localizations/<code>/game_data.toml` inside `languages.pk4` and updated the bundle
    description.
- **Developer Notes**
  - Replaced Pillow and fontTools in `tools/locale_font.py` with pure Python stdlib plus
    `ctypes.CDLL("libfreetype.so.6")`, scanning both `localization.toml` and `game_data.toml`.
  - Moved all 11 root-level `test_*.py` scripts plus `tools/test_brightmaps.py` and
    `tools/test_widescreen_hud.py` into `tests/`, and updated `Makefile`, `justfile`, and
    `.github/workflows/packs.yml` to run `python3 tests/test_packs.py` and
    `python3 -m unittest discover -s tests`.
  - Updated the locale key-count checks in `tests/test_locales.py` (487 UI keys and 758 game keys)
    and fixed a `datetime.UTC` lint in `pack_writer.py`.
  - Skipped Luau replay and feedback tests cleanly when the `luau` CLI is absent in CI.

## [0.4.0] - 2026-12-23

### Added

- **For Players**
  - Added the default-enabled `widescreen-hud.pk4` pack and enabled `brightmaps.pk4` by default.
  - Added the Faithful 4x toolchain: capture replay, ComfyUI upscaling, 122 independently selectable
    texture packs plus an optional 4x display preset, editable GLB exports for all 200 USA maps, and
    an offline pack browser and comparison pages. See `docs/faithful.md`.
- **For Modders**
  - Added the `brightmaps.pk4` generator, lighting mapping, and expanded full-coverage rules across
    13 categories (`--all-categories`).
  - Added `modernize_assets.py`, an optional 60fps opening pack recipe, and an artist guide.
  - Added transport-agnostic catalog tooling, separated example mods, a deduplicated `schema = 1`
    Studio workspace, and a chaiNNer template bridge.
  - Added area animation tools in the shared Rune editor: compare against the original by step or
    elapsed time, export an indexed PNG with timing JSON, and import pose or timing changes as one
    undo step.
  - Added checking field drafts in Enhanced from desktop or the CLI, keeping both 1x captures in
    Scenes for comparison and composition.
  - Added identical enemy record matching while keeping uncertain sprite assignments visible.
- **For Developers**
  - Added a cross-OS `Makefile`, `justfile`, PR template, and single-schema guard.
  - Shared sprite playback and export code between Game files and the Field editor, and skipped an
    extra background draw under the web map.

### Changed

- **For Players**
  - `build.py` now builds `languages.pk4`, three optional script packs (`battle-chain`,
    `elite-affixes`, `seeded-remix`), two declarative data packs (`brightmaps`, `widescreen-hud`),
    and the optional `remaster.zip` (`#32`).
- **For Modders**
  - Unified pack manifests and templates on `schema = 1` and made pack builds incremental and
    deterministic.
  - Opened Maps in its isometric view by default, and served private LAN Studio binds over HTTPS
    with a generated certificate so browsers expose WebGPU.
  - `packs/brightmaps/mapping.toml` retains built-in `atmosphere_preset` IDs and drops references to
    the retired `modern-atmosphere` pack files (`#32`).

### Fixed

- **For Developers**
  - Run the pure-Python `.github/workflows/packs.yml` verification job directly on `ubuntu-24.04` so
    pack releases do not wait on self-hosted C++ runner slots (`#30`).
  - Fixed the vacuous schema guard, dropped dead aliases, and formatted repository files.

### Removed

- **For Players**
  - Retired `haptic-feedback.pk4`; controller haptics are now handled directly by Enhanced's native
    multi-phase haptics engine, `schema = 1` TOML profiles, and the `haptics.play` scripting API.
  - Retired `second-wind`, `shared-training`, `field-triage`, `master-guard`, `tactical-hard`, and
    `modern-atmosphere`; those gameplay features and the seven area atmosphere presets are now built
    natively into `bof3-enhanced` (`#32`).
- **For Modders**
  - Removed the six overlay theme packs and `themes.pk4` from the pack build. Enhanced keeps support
    for existing theme archives.

## [0.3.0] - 2026-12-20

### Added

- **For Players**
  - Added the `battle-chain` script pack: consecutive victories build a 1.0x-1.5x reward chain with
    pity ramps for drops, steals, and Examine.
  - Added `elite-affixes`: a configurable chance to promote one non-boss random encounter foe into a
    readable single-affix Elite with EX-safe stats and bonus loot.
  - Added `haptic-feedback`: distinct controller rumble cues for physical hits, crits, spells,
    dragon shifts, bosses, fishing, chests, and low HP.
  - Added `master-guard`: protects Master level-up stat gains, speeds up lessons, teaches all ready
    skills at once, and improves Examine odds.
  - Added `seeded-remix`: seeded area omens, deterministic per-seed shop price swings, and 200-item
    stacks.
  - Added `tactical-hard`: tougher foes, higher damage caps, sharper enemy strikes, stronger
    Reprisal counters, and bonus tactical victory loot.
- **For Modders**
  - Added the 4x texture pack builder `texture_pack.py`: `prepare` turns `--dump-textures` captures
    into padded 1x RGB PNGs and a selection manifest; `build` packs upscaled 4x PNGs into a
    selectable texture mod with a `schema_version = 2` profile (4x texture scaling for all textures,
    nearest texture filtering, bicubic output, precise geometry, debanding, 24-bit color, and chroma
    smoothing). See `README.md`.

### Changed

- **For Modders**
  - All nine script packs now use strict named-type Luau (`--!strict`) validated against the Mod API
    v1 types. Archives deflate text and scripts while storing pre-compressed media, reducing pack
    sizes.
  - `remaster.zip` profiles now use the canonical `schema_version = 2` nested `[display.*]` and
    `[audio.output]` sections. The 2x Remaster profile uses 2x texture scaling for all textures,
    nearest filtering, sharp bilinear output, debanding, chroma smoothing, 24-bit color, and Clear
    sound character; `--light` keeps the 1x profile with texture scaling and debanding off. See
    `docs/remaster.md`.

## [0.2.1] - 2026-12-15

### Changed

- **For Developers**
  - Migrated `.github/workflows/packs.yml` to run reproducible builds and validation online on
    `ubuntu-latest`.

### Removed

- **For Players**
  - Removed the `bounty`, `nightfall`, `teepo`, and `wildcard` script packs. The official release
    catalog now ships five validated `.pk4` packs: `field-triage.pk4`, `second-wind.pk4`,
    `shared-training.pk4`, `themes.pk4`, and `languages.pk4`.

## [0.2.0] - 2026-12-15

### Added

- **For Players**
  - Added the `remaster.zip` kit: a ready-to-use **Remaster** profile (`mods/remaster.pk4`) plus an
    offline generator for a brighter private font page and a 1x profile for slower hardware. See
    `docs/remaster.md`. It needs an Enhanced build with Adaptive scaling and Sound Character.
- **For Modders**
  - Added `studio.py`, which takes your US CUE and an output folder and writes a private profile
    with editable PNG sheets, and `remaster.py --edits`, which packs your PNG and WAV changes. Both
    need the `bof3` tool from bof3-tools on `PATH` (or `--tool PATH`); the ready profile needs
    neither Python nor the tools. See `docs/remaster.md`.
  - Ported seven gameplay script packs (`bounty`, `field-triage`, `nightfall`, `second-wind`,
    `shared-training`, `teepo`, `wildcard`) to Mod API v1 (`api_version = 1`, `api = 1`,
    `scripts/control.luau`) with reproducible PK4 builds and schema checks.

### Changed

- **For Players**
  - Languages now ship as one `languages.pk4` and themes as one `themes.pk4`, replacing the 13
    language and 6 theme archives. Entry IDs are unchanged, so saved language and theme choices carry
    over. Neither bundle is a Mod Store pack.
  - All 13 languages cover the current menu: 395 keys, up from 369. New: the Play tab (Quick Save,
    Quick Load, Save to Card, Return to Title, Soft Reset, Screenshot), Startup & Title, Search and
    Unbind hints, Sound Character, and the Adaptive texture scaler.
  - The Game tab is now **Gameplay**, and Textures is now **Rendering & Textures**. Language and
    Mods are under **Gameplay**.
  - Clearer filter names: the texture scaler reads **MMPX (Pixel Art)**, distinct from the **Pixel
    Art AA** filter, and the sharpening filters read **Sharpen (CAS)** and **AMD FSR 1**.
  - Japanese, Chinese, and Korean bitmap fonts gain the glyphs the new text uses.
  - Delete the old per-language `locale-*.pk4` and per-theme `.pk4` files from `mods/` before adding
    `languages.pk4` and `themes.pk4`. Enhanced skips every copy of a duplicated ID, so leaving both
    hides that language or theme.

## [0.1.0] - 2026-12-13

### Added

- **For Players**
  - The 32 archives include 19 optional packs and 13 menu languages. Enhanced 0.1.0 already includes
    the language set. Choose **Game → Language** to switch offline.
  - Each language covers the full Enhanced settings catalog at the time, synced with the current
    menu labels. Dialogue still comes from the original disc.
- **For Developers**
  - All runtime scripts pass strict Luau analysis and reproducible pack builds.

## [0.1.0-rc.3] - 2026-12-13

### Added

- **For Players**
  - Enhanced RC3 includes all 19 optional packs and 13 menu languages. Choose mods in **Game →
    Mods**. Use RC3 for this set of scripts.
  - Added Black Lantern to the five existing themes. Lagoon, Orchid, and Solstice also get pixel
    emblems.
  - Ember HD and Aurora use brightmaps for selected colors in upscaled textures. HD, Comfort, and
    Aurora scale sprites and scenery. Light keeps the original camera width.
  - Nightfall can turn eligible random encounters into elite fights. Bounty and Wildcard raise their
    stakes as you progress. Shared Training, Second Wind, and Field Triage add seeded rewards. Auto
    Battle and Teepo Scout pay more for drills later in the story.
  - Added Nightfall's Black Lantern omen: it puts your pact reward at stake. End the fight with
    everyone healthy for Zenny or one ally wounded and nobody fallen for EXP. More injuries cost the
    pact bonus. You keep the normal battle rewards. The Echo event cannot duplicate this wager.
  - Added Rewind Memory and its help text, bringing each catalog to 339 keys.
  - The 13 menu catalogs now explain the visible effect of graphics settings in plain language.
- **For Modders**
  - Added the Round Scout starter with strict Luau types, an example, and a fixture. The new round
    callback lets Nightfall react to enemy HP during scripted and random encounters.

## [0.1.0-rc.2] - 2026-12-13

### Added

- **For Players**
  - Enhanced desktop can browse the public catalog in **Game → Mod Store**. Confirm installs there
    and enable downloaded packs separately in **Game → Mods**.
  - Enhanced now ships with 13 regional menu catalogs. Each covers 337 keys. Choose **Game →
    Language** or follow the system setting. Six archives include extra bitmap glyphs and font
    licenses.
  - Polish and Russian use narrower bitmap cells so longer labels fit the Game menu.
  - The European and Brazilian Portuguese catalogs use distinct controller and menu terminology.
  - Added Shared Training, which offsets part of the group EXP split, and Field Triage, which
    restores HP and AP after difficult victories. The release includes 18 optional packs and 13
    language PK4s.
- **For Developers**
  - Manual save states record enabled pack fingerprints and the seed in a sibling `.mods` file.
    Enhanced warns when they differ from the current run.
  - Pack checks now require strict Luau analysis against the frozen v1 hook context, including
    generated legacy victory callbacks. Seasonal emblem source files live under `assets/`.
  - The catalog generator records the exact size and SHA-256 digest of each release archive.

## [0.1.0-rc.1] - 2026-12-13

### Added

- **For Players**
  - Six portable scripts can run together. Nightfall adds six vows, shrines, escalating challenges and
    seeded events. Teepo Scout, Bounty, Wildcard, Auto Battle, and Second Wind work independently.
  - Five selectable Ember profiles cover 2x and 4x rendering, selective glow, flash reduction, and
    contrast-adaptive sharpening. Profiles restore previous settings when disabled.
  - Five overlay themes include Christmas and 30th Anniversary with separate pixel textures inside
    their own PK4 mounts.
  - Enhanced desktop RC1 supports live selection. Older direct plugin launches still work for
    compatible hooks. Use a separate save folder for a modded run.

## [0.1.0-preview.2] - 2026-12-12

### Added

- **For Players**
  - Enhanced preview 4 can mount the packs directly. Select a display profile with `--config` and a
    trusted Luau v1 runtime script with `--plugin`.
  - Nightfall adds Ash, Gilt, and Hollow reward paths, six rotating pacts, elite bounties, and the
    Black Lantern challenge. Area, seed, and battle results determine bonuses and costs.
  - Teepo scout offers field and post-battle advice. It leaves the roster and saves unchanged.
  - Ember HD adds Aurora with a lavender and gold glow. Its generator accepts one to four custom RGB
    colors. HD, Light, and Comfort remain available.
  - Older Expedition and scout profiles require a separate native development build.

## [0.1.0-preview.1] - 2026-12-12

### Added

- **For Players**
  - Enhanced ships three profiles with optional widescreen, glow, texture scaling, and comfort
    settings.
  - Nightfall ships four profiles for seeded relics, three charms, quick victories, and darker
    visuals.
  - Both packs include strict Luau source and generated TOML settings. The native Enhanced runtime
    applies the effects. Use a separate save directory for Nightfall.

[0.1.0]: https://github.com/raulcorreia7/bof3-modpacks/releases/tag/v0.1.0
[0.1.0-preview.1]: https://github.com/raulcorreia7/bof3-modpacks/releases/tag/v0.1.0-preview.1
[0.1.0-preview.2]: https://github.com/raulcorreia7/bof3-modpacks/releases/tag/v0.1.0-preview.2
[0.1.0-rc.1]: https://github.com/raulcorreia7/bof3-modpacks/releases/tag/v0.1.0-rc.1
[0.1.0-rc.2]: https://github.com/raulcorreia7/bof3-modpacks/releases/tag/v0.1.0-rc.2
[0.1.0-rc.3]: https://github.com/raulcorreia7/bof3-modpacks/releases/tag/v0.1.0-rc.3
[0.2.0]: https://github.com/raulcorreia7/bof3-modpacks/releases/tag/v0.2.0
[0.2.1]: https://github.com/raulcorreia7/bof3-modpacks/releases/tag/v0.2.1
[0.3.0]: https://github.com/raulcorreia7/bof3-modpacks/releases/tag/v0.3.0
[0.4.0]: https://github.com/raulcorreia7/bof3-modpacks/compare/v0.3.0...v0.4.0
[0.5.0]: https://github.com/raulcorreia7/bof3-modpacks/compare/v0.4.0...v0.5.0
[0.6.0]: https://github.com/raulcorreia7/bof3-modpacks/compare/v0.5.0...v0.6.0
[0.6.1]: https://github.com/raulcorreia7/bof3-modpacks/compare/v0.6.0...v0.6.1
[0.7.0]: https://github.com/raulcorreia7/bof3-modpacks/compare/v0.6.1...v0.7.0
[unreleased]: https://github.com/raulcorreia7/bof3-modpacks/compare/v0.7.0...HEAD
