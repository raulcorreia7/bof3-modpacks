# Shared Training

Recover part of the EXP each ally loses to the victory split when two or more allies survive.
Enhanced RC3 includes this pack. Enable **Shared Training** in **Game → Mods**. Use
`--mod shared-training` for one run.

## Train together

Each surviving ally recovers part of the gap between their normal share and the solo award.
The base starts at 30%. Every five battles, the training boost above 29% doubles from one
point to two, four, eight and finally sixteen. A roll based on the save's battle count and
`--victory-seed` adds zero to five points. Keep everyone standing against a larger enemy
group for five more points. The rate tops out at **50%**.

With 30 EXP split three ways, each ally normally gets 10. On battle 10 with seed 1, the 33%
rate aims for 17 per ally. Beat four enemies without a casualty and the 38% rate targets 18.
The game rounds shares up, so the pack asks for just enough to reach each target, adding 19
or 22 EXP to the pool. Hosts without a battle counter retain the original half-gap rate.

The host limits the bonus to 1,000 EXP and the pool to 9,999,999. A solo survivor, a zero-EXP
victory or a capped increase too small to improve the estimated share earns no bonus. The game
determines the exact EXP recipients. A battle that excludes a living participant can pay a
different share from the estimate. Results from other enabled scripts can affect the final pool,
and EXP earned here persists in your save.

## Check the source

From the `shared-training` source directory, run with Luau 0.750.

```sh
luau-analyze --mode=strict scripts/plugin.luau test_plugin.luau
luau test_plugin.luau
```
