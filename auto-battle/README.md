# Auto Battle

Start ordinary random battles in the game's original Auto mode. Use the normal in-game
cancel control to take over and choose commands for the rest of that fight.

Run this from the extracted pack or the `auto-battle` directory.

```sh
bof3-enhanced "/path/to/game.cue" --plugin scripts/plugin.luau
```

This plugin needs Enhanced with the Luau v1 `on_battle_commands` hook. Earlier builds that
do not recognize the hook reject the plugin. The engine grants `permissions.auto_battle`
once at the eligible idle command menu of an ordinary random battle. It controls which
encounters qualify and keeps manual cancellation in effect. Scripted battles stay manual.

The plugin requests Auto only. It never simulates button presses, chooses spells or changes
rewards. Omit the plugin to start future fights in manual mode.

## Test

```sh
luau-analyze scripts/plugin.luau test_plugin.luau
luau test_plugin.luau
```
