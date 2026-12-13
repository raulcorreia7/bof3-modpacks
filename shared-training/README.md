# Shared Training

Every survivor earns the same EXP as a solo winner when two or more allies survive.
Enable **Shared Training** in **Game → Mods**. Use `--mod shared-training` for one run.

## Train together

The pack tops the EXP pool up to the full award per surviving ally, so the usual split
pays each survivor what winning alone would have paid. With 30 EXP and three survivors,
the pool grows by 60 and each ally receives 30 instead of 10.

The host limits the bonus to 1,000 EXP and the pool to 9,999,999, so large awards may
only get part of the way to an equal solo share. A solo survivor, a zero-EXP victory or
a capped increase too small to improve each share earns no bonus. The game determines
the exact EXP recipients. A battle that excludes a living participant can pay a
different share from the estimate. Results from other enabled scripts can affect the
final pool, and EXP earned here persists in your save. The pack shows no message.

## Check the source

From the `shared-training` source directory, run with Luau 0.750.

```sh
luau-analyze --mode=strict scripts/plugin.luau test_plugin.luau
luau test_plugin.luau
```

## License

MIT, copyright (c) 2026 Raúl Correia and BOF3 contributors; the full text is `LICENSE` in the
bof3-modpacks source.
