# Enhanced mod packs

Use [Linux preview 4](https://github.com/raulcorreia7/bof3-port/releases/tag/desktop-preview.4)
or a compatible Enhanced build with PK4 and Luau API v1. Use your own US disc and a separate save
directory. Classic and Enhanced vanilla mode ignore these extensions.

- [Ember HD](ember-hd/README.md) includes HD, Light, Comfort and Aurora display profiles.
- [Nightfall](nightfall/README.md) adds seeded victory challenges with reward tradeoffs.
- [Teepo scout](teepo/README.md) offers situational field tips and post-battle advice.

## Play

Mount Ember HD with one runtime plugin. The following example loads the Light display profile and
Nightfall's Ash road. Create a fresh save folder before starting.

```sh
mkdir -p nightfall-saves
BOF3_SAVE_DIR="$PWD/nightfall-saves" ./bof3-enhanced "/path/to/game.cue" \
  --pack bof3-ember-hd.pk4 --config pack:light.toml \
  --pack bof3-nightfall.pk4 --plugin pack:scripts/plugin.luau --victory-seed 42
```

For Teepo, replace the Nightfall archive with `bof3-teepo.pk4` and omit the seed. Both archives
provide the same plugin path, so select one per session. Omit the second pack and plugin for
visual changes alone. Omit all flags to restore normal play. Rewards already saved persist.

The older Expedition and scout TOML profiles are provided for development builds with their own
native extensions. The portable plugin launch above works without those extensions. The plugins
do not replace character artwork, change the party roster or add a new campaign.

## Build and test

Use Python 3.11 or newer and Luau 0.750. Run `python3 build.py luau dist`, followed by
`python3 test_packs.py luau`, `luau nightfall/test_plugin.luau` and
`luau teepo/tests/plugin_test.luau`. Generated profiles must match their committed copies.
The ZIP files use a stable order and timestamp. They contain no disc data or interpreter.

## Replay checks

For each plugin, start with a fresh save directory, Light profile and seed 42. Add
`--headless --fast-cd-load --unthrottled --input route.txt --frames 15300 --out obs` to the launch.
Use the flattened `dauna-exterior` route from the port test suite. Run
`python3 check_route.py nightfall obs` or `python3 check_route.py teepo obs` on the resulting
report. The check requires the mine, both bosses and the exterior deck in order, and checks
plugin messages. Nightfall must report the expected Ash payout once. The Luau unit cases
check reward math separately. Keep observations and saves out of the packs.
