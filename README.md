# Breath of Fire III Enhanced mods

Choose a new look for Enhanced, translate its settings, or add rules that respond to battles. Use
your own USA game disc. Enhanced RC3 includes 13 menu languages and 19 optional packs. Enable your choices in **Game → Mods**.
[Enhanced desktop releases](https://github.com/raulcorreia7/bof3-downloads/releases) ·
[Mod pack releases](https://github.com/raulcorreia7/bof3-mods/releases) · [Changelog](CHANGELOG.md)

## Get a pack in game

1. For additional packs, pause Enhanced desktop and open **Game → Mod Store**. Select **Refresh Catalog** to connect.
1. Choose a pack, check its source and description, and confirm the install. Install one pack at a
   time.
1. When the store reports **Installed. Enable in Mods.**, go back to **Game → Mods** and enable it.

Opening the store makes no network request until you select **Refresh Catalog**. Enhanced checks the
listed size and SHA-256 digest before installing. Choose publishers and catalogs you trust.

To install manually, copy the individual `.pk4` files into `mods/` next to the executable and launch
Enhanced. Keep the archives intact. The Mods menu can enable several gameplay scripts together and
one pack each for display, theme, and language. Selecting a different pack of the same kind replaces
the active display, theme, or language pack. A changed payload requires enabling the pack again.
Classic and Enhanced in `--vanilla` mode leave the packs inactive.

### Choose what to change

| Pack                                   | What to expect                                                            |
| -------------------------------------- | ------------------------------------------------------------------------- |
| [Ember HD](ember-hd/README.md)         | Five display profiles, from Light to 4× rendering with glow or sharpening |
| [Overlay themes](themes/README.md)     | Black Lantern, Lagoon, Solstice, Orchid, Christmas and 30th Anniversary                 |
| [Overlay languages](locales/README.md) | 13 catalogs in Game → Language, with regional fonts where needed                                |
| [Nightfall](nightfall/README.md)       | Seeded roads, vows, elite encounters and escalating rewards                                     |
| [Teepo Scout](teepo/README.md)         | Field tips and post-battle advice                                         |
| [Auto Battle](auto-battle/README.md)   | Auto at eligible random-battle command menus                              |
| [Second Wind](second-wind/README.md)   | Party recovery after victory                                              |
| [Bounty](bounty/README.md)             | Extra EXP and Zenny at victory                                            |
| [Shared Training](shared-training/README.md) | Offset the EXP split for surviving allies |
| [Field Triage](field-triage/README.md) | Recover after a casualty or a long fight with widespread injuries        |
| [Wildcard](wildcard/README.md)         | Roll for a reward or setback based on how you fight                       |

### Try a single run

Replace the disc and executable paths in this example. An explicit `--mod` selection takes
precedence over the saved selection for that run. Use a separate save folder for scripts that change
rewards or recovery. Those effects remain in any game saves you make while playing.

```sh
mkdir -p nightfall-saves
BOF3_SAVE_DIR="$PWD/nightfall-saves" ./bof3-enhanced "/path/to/game.cue" \
  --mods-dir ./mods --mod ember-hd --mod nightfall --victory-seed 42
```

Keep manual save states and their sibling `.mods` files together. The sidecar records the enabled
pack fingerprints and seed. Enhanced warns if they differ when you load the state. Enable matching
packs yourself in **Game → Mods**. Loading a state leaves your active selection in place.

## Make a pack

A PK4 is a ZIP archive. Put a `mod.toml` manifest at the root and give it a unique lowercase ID with
hyphens. Each manifest selects one payload.

| Pack type        | Payload                    | What it controls                                                      |
| ---------------- | -------------------------- | --------------------------------------------------------------------- |
| Display profile  | `profile.toml`             | Immediate video settings, with an optional glow palette               |
| Overlay theme    | `theme.toml`               | Menu colors, with an optional indexed emblem under `assets/`          |
| Overlay language | `assets/localization.toml` | UTF-8 translations for supported Enhanced overlay strings             |
| Gameplay script  | `scripts/plugin.luau`      | Callbacks for session start, area entry, battle start, battle commands and victory |

Store Luau source in `scripts/` and media in `assets/`. Menu themes and translations use their own
pack data. The game continues to load its original assets from your disc. The Enhanced download
includes the format reference in `docs/packs.md` and the hook reference in `docs/plugin-luau.md`.

### Write a gameplay callback

Start with [Round Scout](sdk/README.md). Its strict Luau test imports the same
[v1 types](sdk/api.luau) used to check all eight gameplay packs. The example uses
`on_battle_round` to count living enemies at the first command menu.

Start the file with `--!strict` and return a table with `api_version = 1` and the hooks you use.
Declare context fields `read` in Luau and keep the source within 12 KiB. Enhanced freezes the context
and gives each callback a fresh VM. Only victory supplies `game.victory`. Check the permission for
each effect before returning it.

```luau
--!strict
type Context = {read permissions: {read message: boolean}}

local function welcome(ctx: Context): {message: string}?
    return if ctx.permissions.message then {message = "Ready for the road."} else nil
end

return {api_version = 1, on_session_start = welcome}
```

On RC3, read `ctx.game.world` for the scenario, party, position and current battle when available.
The first eligible `on_battle_commands` callback can request up to 100% extra HP for a random encounter.
One plugin per paid victory may add a supported consumable. Check the corresponding permission first.

Scripts can request a printable ASCII message of up to 96 characters, permitted EXP or Zenny
adjustments and party recovery after victory, or Auto at an eligible battle command menu. Every
victory callback sees the same battle result. Enhanced combines permitted changes and caps each
reward adjustment at 1,000 in either direction.

## Build and verify the source

Use Python 3.11 or newer and Luau 0.750. Put `luau` and `luau-analyze` on `PATH`, or pass the path
to `luau` with `luau-analyze` beside it. Run these commands from this repository's root.

```sh
python3 build.py luau dist/rc3
python3 test_packs.py luau dist/rc3
python3 test_locales.py
python3 -m unittest -v test_catalog
```

`build.py` runs the profile and theme generators, compares their output with the checked-in TOML,
and writes the 32 archives in a stable order with fixed ZIP timestamps. `test_packs.py` type-checks
pack scripts, tests and legacy victory callbacks with strict Luau. It also checks the runtime hooks
against a frozen v1 context, exercises behavior and inspects the archive entries. The workflow
builds twice and compares the resulting bytes.

To prepare the public Mod Store catalog, supply the final archive directory and the actual release
tag.

```sh
python3 catalog.py dist/rc3 v0.1.0-rc.3 > catalog.toml
```

The generator reads each pack's manifest and writes its release URL, SHA-256 digest and byte count.
Compare the catalog against the exact published assets. The public releases carry the finished PK4s,
and the public Mod Store reads the
[official catalog](https://github.com/raulcorreia7/bof3-mods/blob/main/catalog.toml). Build scripts,
pack sources and engine integration tests stay in their development repositories.

### Check a gameplay replay

`check_route.py` checks an Enhanced observation directory from the private integration suite's Dauna
exterior route. Run it with `nightfall`, `teepo` or `multi` and the path to the observations. The
report and log let the check verify scene order and plugin effects. Use seed 42 for this route.
