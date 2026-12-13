# Wildcard

Try to land on seven. Each area has a die roll from 1 to 6, fixed by your seed and the area number.
The overlay shows it on entry. If you see a 4, win in three turns with everyone above half HP to hit
the jackpot.

Enhanced RC3 includes this pack.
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

## Raised stakes

Starting from battle 8, an outnumbered party plays for Raised stakes. At one heat, Lucky
Seven adds 150% to both pools, Bust takes 50% from both, and Pickpocket and Scholar trade 20% of
one pool for 50% of the other. On exactly eight with one wounded ally and zero KOs, Insurance adds
35% EXP and leaves Zenny alone.

Add one heat every eight battles after battle 8, up to six from progression, and one heat
per enemy beyond your party size, up to four from enemies. Raised stakes start growing above
one heat. At heats two through five they add 20, 60, 140, and 300 percentage points to gains,
respectively, with 300 as the ceiling. One quarter of that increase applies to losses, capped
at 90% for Bust and 65% for the single-pool trades.

From battle 8 a separate draw keyed to your seed, area, encounter and battle count can send
any party All in. Progress and being outnumbered make that draw more likely. Scoring seven All in
adds 225% to both pools at zero heat. At heats one through four, the gain rises to 245%, 285%,
365%, and 525%, then stops. Any other score loses 60% from both pools at zero heat, rising to
64%, 72%, 88%, and 90% at the same steps before the cap.

Reach seven cleanly at Raised stakes to request a Wisdom Seed, or All in to request a Panacea.
Insurance requests a Healing Herb. The host can award at most one script consumable per victory,
and the item needs room in its inventory stack.

Each adjustment rounds its magnitude down, then uses a minimum of 1 and a maximum of 1000. A
positive reward stays between 1 and 9,999,999. Empty, negative or over-limit rewards stay unchanged.
Effects apply to the current fight's payout. The roll announcement requires message permission,
and payout adjustments require reward permission.

Change the seed to reshuffle the dice. Turn Wildcard off in **Game → Mods** to stop future rolls.
Saved outcomes persist.

## Check the source

From the `wildcard` source directory, run with Luau 0.750.

```sh
luau-analyze --mode=strict scripts/plugin.luau test_plugin.luau
luau test_plugin.luau
```
