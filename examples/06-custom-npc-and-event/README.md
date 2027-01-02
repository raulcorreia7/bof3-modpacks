# Custom station and event

Adds an interactive Dev Room station, a `bless` console command, and a custom `starter.blessing`
event wired to a toast notification.

## Use it

1. Copy this folder into `mods/` and enable **Custom Station and Event** under **System -> Mods**.
2. Enable **Developer Mode**, open the console, and run `bless` (or enter `devroom` and interact
   with **Starter Mentor**).
3. Edit `scripts/control.luau` and reload with `mods reload` or `--watch-mods`.

Requires `capabilities = ["dev.write", "party.write"]`.
