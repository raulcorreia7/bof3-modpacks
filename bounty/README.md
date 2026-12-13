# Bounty

Earn extra EXP and Zenny at victory. A fight worth 40 EXP and 12 Zenny can grant another 40 EXP and
12 Zenny. A fight worth 1,500 EXP can grant 1,000 extra EXP.

## Play

Install `bof3-bounty.pk4` through **Game → Mod Store** or copy it to `mods/` next to Enhanced.
Enable **Bounty** in **Game → Mods**. Use `--mod bounty` for an explicit launch selection.

Each positive reward grows separately, up to 9,999,999. Empty, negative and already capped rewards
stay as they are. When permissions allow it, the overlay shows the requested bonus. Enhanced
combines reward requests from all active scripts and caps the combined change. Turning Bounty off
stops future bonuses. Existing rewards stay in your save.

## Check the source

From the `bounty` source directory, run with Luau 0.750.

```sh
luau-analyze --mode=strict scripts/plugin.luau test_plugin.luau
luau test_plugin.luau
```
