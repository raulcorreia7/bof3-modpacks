# Second Wind

Ask Enhanced to restore the party after every victory, including fights with no EXP or Zenny.
The engine controls the recovery effect. Second Wind changes no reward amounts.

Run this from the extracted pack or the `second-wind` directory with a compatible Enhanced build.

```sh
bof3-enhanced "/path/to/game.cue" --plugin scripts/plugin.luau
```

The plugin requires the v1 victory hook and `permissions.restore_party`. If that permission is
missing or denied, the plugin stays silent and requests nothing. It never requests recovery on
escape, defeat or area entry. With messages enabled, the overlay confirms the request.

Omit the plugin to disable future recovery. Use a separate save to keep your usual run intact.

## Test

```sh
luau-analyze scripts/plugin.luau test_plugin.luau
luau test_plugin.luau
```
