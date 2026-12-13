# Auto Battle

Start eligible ordinary random battles in the game's Auto mode. Hold the normal in-game Cancel
control to take over for the rest of the fight. Scripted battles stay manual.

## Play

Install `bof3-auto-battle.pk4` through **Game → Mod Store** or copy it to `mods/` next to Enhanced.
Enable **Auto Battle** in **Game → Mods**. Use `--mod auto-battle` for an explicit launch selection.

The `on_battle_commands` callback asks the host to start Auto when `permissions.auto_battle` is
true. Enhanced decides when the command menu is eligible and handles manual cancellation. The
original game chooses Auto's commands. Turn the pack off to start future fights in manual mode.

## Check the source

From the `auto-battle` source directory, run with Luau 0.750.

```sh
luau-analyze --mode=strict scripts/plugin.luau test_plugin.luau
luau test_plugin.luau
```
