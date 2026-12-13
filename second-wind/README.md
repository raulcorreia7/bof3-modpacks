# Second Wind

Recover party HP and AP after a victory when Enhanced grants recovery permission. This applies to
victories with no EXP or Zenny as well. Reward amounts stay the same.

## Play

Install `bof3-second-wind.pk4` through **Game → Mod Store** or copy it to `mods/` next to Enhanced.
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
