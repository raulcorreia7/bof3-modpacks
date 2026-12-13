# Field Triage

Recover HP and AP after a hard-won battle. Enhanced RC3 includes this pack. Enable **Field Triage** in **Game → Mods**.
Use `--mod field-triage` for one run.

## Choose when to finish

If an ally fell, Field Triage requests full recovery. When everyone survives, the round matters.
At least half your party must finish at half HP or lower. That means two wounded allies in a
party of three.

- **Round 3** offers a portable remedy from battle 8. When everyone is wounded, the chance
  starts at 1 in 16 and doubles every eight battles to 8 in 16. Fewer wounded allies reduce
  the winning range in proportion to their share of the party, rounded up. The pack requests
  a Healing Herb. From battle 32, two of the eight winning rolls upgrade to a Vitamin when
  everyone is wounded. The battle count and `--victory-seed` determine the roll.
- **Round 4 or later** requests full recovery instead. Recovery requires Enhanced's recovery
  permission and works even on victories that pay nothing.

Remedies require a paid victory and the host's item permission. Another pack can claim the only
item slot first. A full inventory or stack can prevent delivery. The message reports the request.

The pack uses the same HP and AP refill as Enhanced's party recovery. This can include reserve
characters in the save. Enabled scripts that request recovery on the same victory share one
refill. Keep Second Wind off if you want to recover only after the fights Field Triage qualifies.

## Check the source

From the `field-triage` source directory, run with Luau 0.750.

```sh
luau-analyze --mode=strict scripts/plugin.luau test_plugin.luau
luau test_plugin.luau
```
