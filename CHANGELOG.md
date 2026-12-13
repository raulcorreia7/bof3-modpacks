# Mod pack changelog

## Unreleased

- The 13 menu languages now ship as one `languages.pk4` bundle instead of 13 per-language packs.
  Entry IDs stay `locale-*`, so saved choices are unchanged. The bundle is not a Mod Store pack.
- The six overlay themes now ship as one `themes.pk4` bundle instead of six per-theme packs.
  Entry IDs stay the former pack IDs, so saved theme choices are unchanged. The bundle is not
  a Mod Store pack; Enhanced reads bundle entries in `mods/` next to the single packs.
- Removed Teepo Scout, Wildcard and Field Triage, the Ember Aurora and Ember Comfort profiles,
  and Nightfall's legacy Expedition configurations. The catalog drops from 19 packs to 8.
- Bounty pays more as the road goes on: the base bonus grows at battles 40 and 80, High-stakes
  contracts upgrade more often, and their premium keeps doubling to rank six.
- Shared Training now pays every survivor the full solo EXP share, silently.
- Auto Battle no longer pays victory drills; it starts Auto battles and warns at low HP.
- All menu languages now cover the scaling, encounter, battle-chance, stat-scaling and
  infinite-resource cheat settings, with regenerated bitmap fonts.

## 0.1.0 · 2026-12-13

- The 32 archives include 19 optional packs and 13 menu languages. Enhanced 0.1.0
  already includes the language set. Choose **Game → Language** to switch offline.
- Each language covers the full Enhanced settings catalog at the time, synced with the
  current menu labels. Dialogue still comes from the original disc.
- All runtime scripts pass strict Luau analysis and reproducible pack builds.

## 0.1.0-rc.3 · 2026-12-13

- Enhanced RC3 includes all 19 optional packs and 13 menu languages. Choose mods in **Game → Mods**.
  Use RC3 for this set of scripts.
- The Round Scout starter includes strict Luau types, an example and a fixture. The new round
  callback lets Nightfall react to enemy HP during scripted and random encounters.
- Black Lantern joins the five existing themes. Lagoon, Orchid and Solstice also get pixel emblems.
- Ember HD and Aurora use brightmaps for selected colors in upscaled textures. HD, Comfort and
  Aurora scale sprites and scenery. Light keeps the original camera width.
- Nightfall can turn eligible random encounters into elite fights. Bounty and Wildcard raise their
  stakes as you progress. Shared Training, Second Wind and Field Triage add seeded rewards.
  Auto Battle and Teepo Scout pay more for drills later in the story.
- Nightfall's Black Lantern omen puts your pact reward at stake. End the fight with everyone
  healthy for Zenny or one ally wounded and nobody fallen for EXP. More injuries cost the pact
  bonus. You keep the normal battle rewards. The Echo event cannot duplicate this wager.
- Rewind Memory and its help text bring each catalog to 339 keys.
- The 13 menu catalogs now explain the visible effect of graphics settings in plain language.

## 0.1.0-rc.2 · 2026-12-13

- Enhanced desktop can browse the public catalog in **Game → Mod Store**. Confirm installs there and
  enable downloaded packs separately in **Game → Mods**.
- Enhanced now ships with 13 regional menu catalogs. Each covers 337 keys. Choose **Game → Language**
  or follow the system setting. Six archives include extra bitmap glyphs and font licenses.
- Polish and Russian use narrower bitmap cells so longer labels fit the Game menu.
- The European and Brazilian Portuguese catalogs use distinct controller and menu terminology.
- Added Shared Training, which offsets part of the group EXP split, and Field Triage, which
  restores HP and AP after difficult victories. The release includes 18 optional packs and 13 language PK4s.
- Manual save states record enabled pack fingerprints and the seed in a sibling `.mods` file.
  Enhanced warns when they differ from the current run.
- Pack checks now require strict Luau analysis against the frozen v1 hook context, including
  generated legacy victory callbacks. Seasonal emblem source files live under `assets/`.
- The catalog generator records the exact size and SHA-256 digest of each release archive.

## 0.1.0-rc.1 · 2026-12-13

- Six portable scripts can run together. Nightfall adds six vows, shrines, escalating challenges and
  seeded events. Teepo Scout, Bounty, Wildcard, Auto Battle and Second Wind work independently.
- Five selectable Ember profiles cover 2× and 4× rendering, selective glow, flash reduction and
  contrast-adaptive sharpening. Profiles restore previous settings when disabled.
- Five overlay themes include Christmas and 30th Anniversary with separate pixel textures inside
  their own PK4 mounts.
- Enhanced desktop RC1 supports live selection. Older direct plugin launches still work for
  compatible hooks. Use a separate save folder for a modded run.

## 0.1.0-preview.2 · 2026-12-12

- Enhanced preview 4 can mount the packs directly. Select a display profile with `--config` and a
  trusted Luau v1 runtime script with `--plugin`.
- Nightfall adds Ash, Gilt and Hollow reward paths, six rotating pacts, elite bounties and the Black
  Lantern challenge. Area, seed and battle results determine bonuses and costs.
- Teepo scout offers field and post-battle advice. It leaves the roster and saves unchanged.
- Ember HD adds Aurora with a lavender and gold glow. Its generator accepts one to four custom RGB
  colors. HD, Light and Comfort remain available.
- Older Expedition and scout profiles require a separate native development build.

## 0.1.0-preview.1 · 2026-12-12

- Ember HD ships three profiles with optional widescreen, glow, texture scaling and comfort
  settings.
- Nightfall ships four profiles for seeded relics, three charms, quick victories and darker visuals.
- Both packs include strict Luau source and generated TOML settings. The native Enhanced runtime
  applies the effects. Use a separate save directory for Nightfall.
