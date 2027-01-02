# Balance profile

Combines a `profile.toml` visual preset with a Stage 1 `scripts/data.luau` patch in one pack.

## Use it

1. Edit `profile.toml` to tune display, audio, or control defaults (`schema_version = 1`).
2. Edit `scripts/data.luau` to adjust table fields such as spell `cost` or item `price`.
3. Copy this folder into `mods/` and enable **Balance Profile** under **System -> Mods** (or pass
   `--mods-dir ./mods --mod balance-profile`).
