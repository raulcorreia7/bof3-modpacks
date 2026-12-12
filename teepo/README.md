# Teepo scout

Teepo offers field tips and post-battle advice through Enhanced's message overlay. Use an
Enhanced build with Luau plugin API v1 and your own US disc. Load the packaged plugin directly.

```sh
bof3-enhanced "/path/to/game.cue" --pack "/path/to/bof3-teepo.pk4" --plugin pack:scripts/plugin.luau
```

For a loose copy, run this from the extracted pack or this source directory.

```sh
bof3-enhanced "/path/to/game.cue" --plugin scripts/plugin.luau
```

Look for **Teepo - I'll keep watch. You lead.** in the overlay or log at startup. Omit the
plugin to turn it off. Classic and vanilla mode do not run it. The direct `--plugin` flag selects one file. Use Game → Mods to combine this
pack with other scripts on Enhanced desktop RC1.

## When Teepo speaks

- Entering selected areas prompts local advice. At fishing spots, fast-forward changes the tip.
  The adult Dauna Mine line uses that specific area ID. The API does not expose character ages.
- After victory, a fallen ally takes priority over wounded allies. Wounded means alive at half
  HP or less. Long random battles can prompt a tactics tip. Routine wins get a tip only when
  the battle count is divisible by three. Add `--victory-seed 42` to vary the rotation.
- After the Dragon Lord and Myria battles the scout stays silent. Most area transitions are
  quiet too.

This is a message-only companion. It cannot see the active roster, read enemy HP during a fight,
recruit or render a character, or play voices. It leaves rewards and saves unchanged.

## Source and compatibility

Edit `scripts/plugin.luau` to change the advice. Keep each complete message within 96 printable
ASCII characters. Run the tests from this directory with Luau 0.750.

```sh
luau-analyze scripts/plugin.luau tests/plugin_test.luau
luau tests/plugin_test.luau
```

The older `teepo.toml` profile and `scripts/main.luau` generator are preserved for builds that
explicitly support `--teepo-pack`. The current plugin reads its dialogue from the Luau file.
To regenerate the legacy profile, run `luau scripts/main.luau -a teepo > teepo.toml`.
