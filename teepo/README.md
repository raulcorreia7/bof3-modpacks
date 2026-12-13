# Teepo Scout

Get field tips and post-battle advice in Enhanced's message overlay. Install `bof3-teepo.pk4`
through **Game → Mod Store** or copy it to `mods/` next to Enhanced. Enable **Teepo Scout** in
**Game → Mods**. Use `--mod teepo` for an explicit launch selection.

Watch for **Teepo - I'll keep watch. You lead.** at session start. Teepo's advice uses the area and
the last battle result. The party roster and reward amounts stay the same.

## When Teepo speaks

- Entering selected areas prompts local advice. At fishing spots, fast-forward changes the tip.
  Teepo picks the adult Dauna Mine line from the area ID.
- After victory, a fallen ally takes priority over wounded allies. Wounded means alive at half HP or
  less. Long random battles can prompt a tactics tip. Routine wins get a tip only when the battle
  count is divisible by three. Add `--victory-seed 42` to vary the rotation.
- After the Dragon Lord and Myria battles the scout stays silent. Most area transitions are quiet
  too.

## Source and compatibility

Edit `scripts/plugin.luau` to change the advice. Keep each complete message within 96 printable
ASCII characters. Run the tests from this directory with Luau 0.750.

```sh
luau-analyze --mode=strict scripts/plugin.luau tests/plugin_test.luau
luau tests/plugin_test.luau
```

The archive includes `teepo.toml` for older development builds that support `--teepo-pack`. Enhanced
desktop RC2 takes the advice from `scripts/plugin.luau`. To generate the legacy profile, run
`luau scripts/main.luau -a teepo` from the pack directory.
