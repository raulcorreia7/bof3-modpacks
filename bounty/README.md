# Bounty

Double the EXP and Zenny from victories within Enhanced's reward limits. Earn 40 EXP and
12 Zenny and Bounty adds another 40 and 12. A 1500 EXP payout earns 1000 extra EXP, the
maximum adjustment per reward type.

Run this from the extracted pack or the `bounty` directory with Enhanced's Luau v1 support.

```sh
bof3-enhanced "/path/to/game.cue" --plugin scripts/plugin.luau
```

Each positive reward grows independently up to 9,999,999. Empty, negative and already capped
rewards stay unchanged. The overlay displays the requested extras when messages are permitted.
If the engine denies reward changes, the plugin does nothing.

Omit the plugin to stop future bonuses. Existing rewards remain in your save.

## Test

```sh
luau-analyze scripts/plugin.luau test_plugin.luau
luau test_plugin.luau
```
