# Field Triage

Recover HP and AP after a hard-won battle. Build `bof3-field-triage.pk4` with the
[repository build command](../README.md#build-and-verify-the-source).
Copy it into `mods/` next to Enhanced and enable **Field Triage** in **Game → Mods**.
Use `--mod field-triage` for one run.

Field Triage requests recovery at victory if an ally fell. It also triggers after four or more
rounds if at least half the battle roster finishes alive at half HP or lower. For example, two
wounded allies qualify in a three-person party. Recovery works on qualifying zero-payout victories
and requires Enhanced's recovery permission.

The pack uses the same HP and AP refill as Enhanced's party recovery. This can include reserve
characters in the save. Enabled scripts that request recovery on the same victory share one
refill. Keep Second Wind off if you want to recover only after the fights Field Triage qualifies.

## Check the source

From the `field-triage` source directory, run with Luau 0.750.

```sh
luau-analyze --mode=strict scripts/plugin.luau test_plugin.luau
luau test_plugin.luau
```
