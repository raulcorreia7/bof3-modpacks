# Shared Training

Recover part of the EXP each ally loses to the victory split when two or more allies survive.
Build `bof3-shared-training.pk4` with the [repository build command](../README.md#build-and-verify-the-source).
Copy it into `mods/` next to Enhanced and enable **Shared Training** in **Game → Mods**. Use
`--mod shared-training` for one run.

The pack estimates the normal per-ally award by dividing the EXP pool by the number of living
battle participants and rounding up. It moves that estimate halfway toward the solo award,
rounding the increase up. With 30 EXP and three living allies, the estimated share is 10 EXP.
Shared Training requests another 28 EXP to bring the pool to 58 and the estimated share to 20.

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
