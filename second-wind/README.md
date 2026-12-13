# Second Wind

Recover party HP and AP after a victory when Enhanced grants recovery permission. This applies to
victories with no EXP or Zenny as well. EXP and Zenny stay the same.

## Win cleanly

Defeat at least two enemies in one or two rounds with everyone above half HP. From battle
10 on the save counter, these wins have a 1 in 48 chance of a supply request. The number of
winning rolls doubles every ten battles, reaching **8 in 48** at battle 40.

Second Wind requests an Antidote. From battle 30, one quarter of winning rolls upgrade to a
Panacea. The battle count and `--victory-seed` determine the roll. Missing the challenge
leaves your usual recovery intact.

Only a paid victory with item permission qualifies. Another pack can claim the item slot first.
The message reports the request, which can fail if the inventory or item stack is full.

## Play

Enhanced RC3 includes this pack.
Enable **Second Wind** in **Game → Mods**. Use `--mod second-wind` for an explicit launch selection.

The victory callback requests recovery only when `permissions.restore_party` is true. Enhanced
applies the recovery. If messages are enabled, the overlay reports the request. Turning Second Wind
off stops future requests. Use a separate save folder to keep your usual run intact.

## Check the source

From the `second-wind` source directory, run with Luau 0.750.

```sh
luau-analyze --mode=strict scripts/plugin.luau test_plugin.luau
luau test_plugin.luau
```

## License

MIT, copyright (c) 2026 Raúl Correia and BOF3 contributors; the full text is `LICENSE` in the
bof3-modpacks source.
