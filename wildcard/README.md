# Wildcard

Try to land on seven. Each area has a die roll from 1 to 6, fixed by your seed and the area
number. The overlay shows it on entry. If you see a 4, win in three turns with everyone above
half HP to hit the jackpot.

Run this from the extracted pack or the `wildcard` directory with Enhanced's Luau v1 support.
Use a separate save because some outcomes reduce the current fight's rewards.

```sh
bof3-enhanced "/path/to/game.cue" --plugin scripts/plugin.luau --victory-seed 42
```

At victory, add the turn count to the die. Add one point per surviving ally at half HP or less
and two per fallen ally. A two-turn win on a 4 with one wounded ally also lands on seven.

| Score | Draw | EXP | Zenny |
| --- | --- | --- | --- |
| Below 7 | Pickpocket | -10% | +25% |
| 7 | Lucky seven | +100% | +100% |
| 8 to 10 | Scholar | +25% | -10% |
| Above 10 | Bust | -25% | -25% |

Each adjustment rounds its magnitude down, then uses a minimum of 1 and a maximum of 1000.
A positive reward stays between 1 and 9,999,999. Empty, negative or over-limit rewards stay
unchanged. The plugin never spends banked cash or removes earned levels. If reward permission
is denied, it skips both the roll announcement and payout.

Change the seed to reshuffle the dice. Omit the plugin to stop drawing. Saved outcomes persist.

## Test

```sh
luau-analyze scripts/plugin.luau test_plugin.luau
luau test_plugin.luau
```
