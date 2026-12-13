# Make a pack

## Pack layout

A PK4 is a ZIP archive. Put a `mod.toml` manifest at the root and give it a unique lowercase ID with
hyphens. Each manifest selects one payload.

| Pack type        | Payload                    | What it controls                                                                   |
| ---------------- | -------------------------- | ---------------------------------------------------------------------------------- |
| Display profile  | `profile.toml`             | Immediate video settings, with an optional glow palette                            |
| Overlay theme    | `theme.toml`               | Menu colors, with an optional indexed emblem under `assets/`                       |
| Overlay language | `assets/localization.toml` | UTF-8 translations for supported Enhanced overlay strings                          |
| Gameplay script  | `scripts/plugin.luau`      | Callbacks for session start, area entry, battle start, battle commands and victory |

Store Luau source in `scripts/` and media in `assets/`. Menu themes and translations use their own
pack data. The game continues to load its original assets from your disc. The Enhanced download
includes the format reference in `docs/packs.md` and the hook reference in `docs/plugin-luau.md`.

## Write a gameplay callback

Start with [Round Scout](../sdk/README.md). Its strict Luau test imports the same
[v1 types](../sdk/api.luau) used to check all five shipped gameplay packs. The example uses
`on_battle_round` to count living enemies at the first command menu.

Start the file with `--!strict` and return a table with `api_version = 1` and the hooks you use.
Declare context fields `read` in Luau and keep the source within 12 KiB. Enhanced freezes the context
and gives each callback a fresh VM. Only victory supplies `game.victory`. Check the permission for
each effect before returning it.

```luau
--!strict
type Context = {read permissions: {read message: boolean}}

local function welcome(ctx: Context): {message: string}?
    return if ctx.permissions.message then {message = "Ready for the road."} else nil
end

return {api_version = 1, on_session_start = welcome}
```

On RC3, read `ctx.game.world` for the scenario, party, position and current battle when available.
The first eligible `on_battle_commands` callback can request up to 100% extra HP for a random encounter.
One plugin per paid victory may add a supported consumable. Check the corresponding permission first.

Scripts can request a printable ASCII message of up to 96 characters, permitted EXP or Zenny
adjustments and party recovery after victory, or Auto at an eligible battle command menu. Every
victory callback sees the same battle result. Enhanced combines permitted changes and caps each
reward adjustment at 1,000 in either direction.
