# Enhanced modpacks

Use the [Enhanced desktop release](https://github.com/raulcorreia7/bof3-downloads/releases)
and your own US game disc. Download trusted PK4s from the
[separate mod releases](https://github.com/raulcorreia7/bof3-mods/releases).
Copy them into the `mods` folder beside the executable and open **Game → Mods**.
New packs start disabled. Choose one display profile, one theme and any combination of scripts.
Changing a pack's payload requires enabling it again.

## Choose a pack

| Pack | What changes |
| --- | --- |
| [Ember HD](ember-hd/README.md) | Choose Light, HD, Comfort, Aurora or Prism. Aurora adds a violet and gold glow mask. |
| [Overlay themes](themes/README.md) | Lagoon, Solstice, Orchid, Christmas and 30th Anniversary each replace the previous theme. |
| [Nightfall](nightfall/README.md) | Take on seeded challenges, vows, shrines and risk-reward events across your existing playthrough. |
| [Teepo Scout](teepo/README.md) | Get field tips and post-battle advice. The party roster stays the same. |
| [Auto Battle](auto-battle/README.md) | Start Auto for eligible random encounters. Manual input takes priority. |
| [Second Wind](second-wind/README.md) | Recover party HP and AP following a victory. |
| [Bounty](bounty/README.md) | Double eligible EXP and Zenny within the game's adjustment limits. |
| [Wildcard](wildcard/README.md) | Roll a seeded prize or penalty after each fight. |

## Try a single run

Create a separate save folder. Replace the disc path and use the pack IDs you want.
Explicit selections ignore your saved mod list for that run.

```sh
mkdir -p nightfall-saves
BOF3_SAVE_DIR="$PWD/nightfall-saves" ./bof3-enhanced "/path/to/game.cue" \
  --mods-dir ./mods --mod ember-hd --mod lagoon --mod nightfall --mod teepo \
  --mod bounty --mod second-wind --mod auto-battle --mod wildcard --victory-seed 42
```

All scripts see the same battle result. The host applies the sum once, limited to a change
of 1,000 in each direction per reward. Disabling a script stops its future events. Keep a
backup because rewards and recovery already saved remain in the game. Keep manual state
files and their `.mods` sidecars together. A sidecar records the selected pack fingerprints
and seed and cannot load code.

Classic and Enhanced's `--vanilla` mode skip these packs. Older native Expedition profiles
require separate development features. The portable scripts keep the existing story, maps
and enemies. The HD profiles process your disc artwork at runtime.

## Build and test

Use Python 3.11 or newer and Luau 0.750. Run `python3 build.py luau dist`, followed by
`python3 test_packs.py luau`, `luau nightfall/test_plugin.luau` and
`luau teepo/tests/plugin_test.luau`. Generated profiles must match their committed copies.
The ZIP files use a stable order and timestamp. They contain no disc data or interpreter.

## Generate the store catalog

Run `python3 catalog.py dist/live v0.1.0-rc.1 > catalog.toml` for the release's built PK4s.
The generator reads `mod.toml` inside each archive and writes the name, description, download URL,
SHA-256 digest and byte count in pack ID order. Use the actual public release tag. Compare every
URL, digest and byte count with the published assets before updating the
[official catalog](https://github.com/raulcorreia7/bof3-mods/blob/main/catalog.toml).
Run `python3 -m unittest -v test_catalog` to check the generator.

## Replay checks

For each plugin or the eight-pack example, start with a fresh save directory, Light profile and seed 42. Add
`--headless --fast-cd-load --unthrottled --input route.txt --frames 15300 --out obs` to the launch.
Use the flattened `dauna-exterior` route from the port test suite. Run
`python3 check_route.py nightfall obs`, `python3 check_route.py teepo obs` or `python3 check_route.py multi obs` on the resulting
report. The check requires the mine, both bosses and the exterior deck in order, and checks
plugin messages. Nightfall must report the expected Ash payout once. The Luau unit cases
check reward math separately. Keep observations and saves out of the packs.
