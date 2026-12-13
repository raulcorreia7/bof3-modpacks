# Auto Battle

Start eligible ordinary random battles in the game's Auto mode. Hold the normal in-game Cancel
control to take over for the rest of the fight. Scripted battles stay manual.

## Play

Enhanced RC3 includes this pack.
Enable **Auto Battle** in **Game → Mods**. Use `--mod auto-battle` for an explicit launch selection.

The `on_battle_commands` callback asks the host to start Auto when `permissions.auto_battle` is
true. Enhanced decides when the command menu is eligible and handles manual cancellation. The
original game chooses Auto's commands. Turn the pack off to start future fights in manual mode.

## Tactical drills

On every fifth recorded battle from battle 20 onward, paid random wins with at least two party
members and no falls can earn a small supply reward.

- **Break Ranks** earns an Antidote for defeating at least three enemies in one or two rounds.
- **Hold Ground** earns a Healing Herb for defeating two enemies in exactly three rounds with
  everyone above half HP.

Auto and manual commands both count. Take over with Cancel when the drill calls for a different
tactic. Enhanced limits supplies to one claim per victory across enabled packs and needs room for
the item. A drill also adds 2–4 Zenny, selected from the victory seed and battle number. The
multiplier doubles every 15 battles after battle 20 and stops at 16×, for at most 64 Zenny per
drill.

### Low HP warning

Enhanced RC3 checks the active party as battle begins. If an ally has at most 20% HP, you get a
warning and a sound cue. The threshold rises one point every five battles up to 40%. Hold Cancel to
take over. The warning leaves the decision to you.

## Check the source

From the `auto-battle` source directory, run with Luau 0.750.

```sh
luau-analyze --mode=strict scripts/plugin.luau test_plugin.luau
luau test_plugin.luau
```
