# Nightfall

Your first paid victory draws a relic. The relic might buy you a level or leave you short of cash
for the next shop. Keep your party wounded for a bonus, race the third turn, or try to keep everyone
on their feet.

Use Enhanced with **Game → Expedition**, Blood Hunt and Luau support. Extract this PK4 as a ZIP. Keep your original save
files separate. In a shell on Linux or macOS you can start a fresh run with

```sh
mkdir -p nightfall-saves
cp ash.toml my-run.toml
BOF3_SAVE_DIR="$PWD/nightfall-saves" ./bof3-enhanced --config my-run.toml "/path/to/game.cue"
```

On Windows use PowerShell in a folder containing the game executable and extracted profiles.

```powershell
New-Item -ItemType Directory -Force nightfall-saves
$env:BOF3_SAVE_DIR = "$PWD\nightfall-saves"
Copy-Item ash.toml my-run.toml
.\bof3-enhanced.exe --config my-run.toml "D:\Games\game.cue"
```

## Choose a pact

| Profile | Draw                                                                                                               | Starting charm                                                                                                     |
| ------- | ------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------ |
| Ash     | Trade cash for experience. Phoenix Debt grants 250% EXP plus eight but cuts cash to 40%.                           | Risk adds 25 points to the EXP rate if a living ally has at most half HP. Otherwise the cash rate loses 10 points. |
| Gilt    | Trade levels for cash. Widow's Mint grants triple cash plus ten at half EXP.                                       | Rush adds 35 points to EXP within three turns and always costs 15 points of cash rate.                             |
| Hollow  | Gamble on extremes. Bone Dice can cost three quarters of your cash reward. Midnight Sun raises both rates to 250%. | Mercy adds 25 cash points with no fallen ally. Otherwise it costs 10 EXP points.                                   |
| Eclipse | The script drafts path, charm, dragon soul and spectral weapon from your seed.                                                              | Look in the Expedition menu after launch.                                                                          |

Each path has three regular relics and a rare fourth draw on one in eight rolls. The seed, area,
encounter and battle count determine your draw. Each relic lasts for that victory only. A quick win
within three turns also grants two EXP and three Zenny on positive pools. Effects apply before the
game splits rewards. Existing inventory and banked cash stay untouched. Story progression,
maps and enemy placements stay intact.

## Survive the Blood Hunt

All four profiles enable battle roles and Blood Hunt. Enemies get a 30% boost to their chosen
stat during the hunt. Win a fight that pays EXP or Zenny in one to three rounds with everyone
standing to unlock Duskbrand for this session. A failed attempt leaves the hunt open. Equip
Duskbrand from **Game → Expedition** for +12% power, +10% agility and −4% defense.

The opening gear changes temporary battle stats. It takes no inventory slots.

| Profile | Dragon soul | Spectral weapon |
| --- | --- | --- |
| Ash | Ember (+10% power, −6% intelligence) | Fang (+12% power, −8% defense) |
| Gilt | Rime (+10% intelligence, −6% agility) | Bastion (+12% defense, −8% agility) |
| Hollow | Umbral (+10% agility, −6% power) | Thorn (+12% agility, −8% defense) |
| Eclipse | Seeded pick | Seeded pick |

**Last Light** runs on a paid victory when combat roles are enabled and Luau is available.
Finish with everyone alive and at least one ally at or below half HP. Each wounded ally adds
five EXP, and the party earns three extra Zenny in total. Only positive reward pools receive
bonuses. Without Luau, native relics and battle roles still work.

To play with just the relics and charm, set `combat = false` and `hunt = false`.

The Expedition panel shows the last relic and lets you change path, charm or relic activation for
this session. To start another run, change the seed in a fresh copy or use Luau 0.750 to draft
another profile. The optional third argument chooses a charm from 0 (none) through 3 (Mercy).

```sh
luau scripts/main.luau -a eclipse 83017 > my-run.toml
```

To stack with Ember HD, copy the complete `[expedition]` table, including the closing triple
quotes of `victory_script`, into a fresh copy of the Ember profile. Stop before `[video]`.
Select Nightfall under Display → Screen Filters for the darker palette. The generator runs
outside the game. Only the embedded Last Light callback runs inside Enhanced.
