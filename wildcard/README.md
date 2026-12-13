# Wildcard

Try to land on seven. Each area has a die roll from 1 to 6, fixed by your seed and the area number.
The overlay shows it on entry. If you see a 4, win in three turns with everyone above half HP to hit
the jackpot.

Install `bof3-wildcard.pk4` through **Game → Mod Store** or copy it to `mods/` next to Enhanced.
Enable **Wildcard** in **Game → Mods**. Use a separate save folder because some outcomes reduce the
current fight's rewards. To set a repeatable seed at launch, use `--mod wildcard --victory-seed 42`.

## Score a victory

At victory, add the turn count to the die. Add one point per surviving ally at half HP or less and
two per fallen ally. A two-turn win on a 4 with one wounded ally also lands on seven.

| Score    | Draw        | EXP   | Zenny |
| -------- | ----------- | ----- | ----- |
| Below 7  | Pickpocket  | -10%  | +25%  |
| 7        | Lucky seven | +100% | +100% |
| 8 to 10  | Scholar     | +25%  | -10%  |
| Above 10 | Bust        | -25%  | -25%  |

Each adjustment rounds its magnitude down, then uses a minimum of 1 and a maximum of 1000. A
positive reward stays between 1 and 9,999,999. Empty, negative or over-limit rewards stay unchanged.
Effects apply to the current fight's payout. The roll announcement and payout require reward
permission.

Change the seed to reshuffle the dice. Turn Wildcard off in **Game → Mods** to stop future rolls.
Saved outcomes persist.

## Check the source

From the `wildcard` source directory, run with Luau 0.750.

```sh
luau-analyze --mode=strict scripts/plugin.luau test_plugin.luau
luau test_plugin.luau
```
