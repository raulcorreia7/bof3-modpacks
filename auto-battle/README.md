# Auto Battle

Start eligible ordinary random battles in the game's Auto mode. Hold the normal in-game Cancel
control to take over for the rest of the fight. Scripted battles stay manual.

## Play

Enable **Auto Battle** in **Game → Mods**. Use `--mod auto-battle` for an explicit launch selection.

The `on_battle_commands` callback asks the host to start Auto when `permissions.auto_battle` is
true. Enhanced decides when the command menu is eligible and handles manual cancellation. The
original game chooses Auto's commands. Turn the pack off to start future fights in manual mode.

### Low HP warning

Enhanced checks the active party as battle begins. If an ally has at most 20% HP, you get a
warning and a sound cue. The threshold rises one point every five battles up to 40%. Hold Cancel to
take over. The warning leaves the decision to you.

## Check the source

From the `auto-battle` source directory, run with Luau 0.750.

```sh
luau-analyze --mode=strict scripts/plugin.luau test_plugin.luau
luau test_plugin.luau
```

## License

MIT, copyright (c) 2026 Raúl Correia and BOF3 contributors; the full text is `LICENSE` in the
bof3-modpacks source.
