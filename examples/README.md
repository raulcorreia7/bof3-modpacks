# Starter mod templates

**Category:** `example` · **Tags:** `template`, `luau`, `profile` · **Preview:** [Mods Manager UI](https://raulcorreia7.github.io/bof3-previews/?view=tracks&track=mods-ui)

Copy any folder below into `mods/`, edit one file, and reload without restarting. These templates
stay separate from the official packs in `packs/`.

## Quick start

1. Copy a template folder into your game's `mods/` folder (or zip its contents with `mod.toml` at the
   archive root).
2. Edit one file (for example `ui/cursor_hand.png`, `profile.toml`, or `scripts/control.luau`).
3. Enable the mod under **System -> Mods**, then reload with `Ctrl+F6` in `openbof3` (or run
   `mods reload` / pass `--watch-mods` in `bof3-enhanced`).

## Templates

| Example                                                      | Code needed | What it shows                                                                             |
| ------------------------------------------------------------ | ----------- | ----------------------------------------------------------------------------------------- |
| [`01-dropin-cursor-font/`](01-dropin-cursor-font/)           | None        | Replaces `ui/cursor_hand.png` (2x clean-room PNG) and documents `fonts/ui.ttf`.           |
| [`02-quick-script-double-exp/`](02-quick-script-double-exp/) | 1 number    | `MULTIPLIER` tweak for `battle.exp` and `battle.zenny` via `mod.filter`.                  |
| [`03-balance-profile/`](03-balance-profile/)                 | Minimal     | Combines a `profile.toml` 2x sharp preset with a Stage 1 `scripts/data.luau` patch.       |
| [`04-spell-light-and-haptics/`](04-spell-light-and-haptics/) | Luau        | Spell light pulses, embers, rumble, and `visible_when` / `enabled_when` settings.         |
| [`05-custom-hud-widget/`](05-custom-hud-widget/)             | Luau        | Custom menu page, safe-zone HUD counter, toast, and persistent `mod.storage`.             |
| [`06-custom-npc-and-event/`](06-custom-npc-and-event/)       | Luau        | Dev Room station, `bless` console command, and custom `mod.emit` / `mod.on_custom` event. |
| `hello-toast/`                                               | Luau        | Minimal single-hook toast shown when battle starts.                                       |
| `clean-profile/`                                             | None        | Minimal 2x resolution and sharp bilinear display profile.                                 |

## Pack and host locally

```sh
python3 catalog.py pack examples/02-quick-script-double-exp build/my-catalog/double-exp.zip
python3 catalog.py pack examples/clean-profile build/my-catalog/clean-profile.zip
python3 catalog.py generate build/my-catalog --relative --output build/my-catalog/catalog.toml
python3 catalog.py validate build/my-catalog/catalog.toml --packs-dir build/my-catalog
```

Point Enhanced at the folder with `--mod-source build/my-catalog` (or a `file://` URL). See
[Hosting a catalog](../docs/hosting-a-catalog.md) for HTTPS, GitHub Releases, SFTP, and loopback
HTTP.
