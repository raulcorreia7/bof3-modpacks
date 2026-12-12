# Nightfall

Your first paid victory draws a relic. The relic might buy you a level or leave you short of cash
for the next shop. Keep your party wounded for a bonus, race the third turn, or try to keep everyone
on their feet.

Use Enhanced with **Game → Expedition** support. Extract this PK4 as a ZIP. Keep your original save
files separate. In a shell on Linux or macOS you can start a fresh run with

```sh
mkdir -p nightfall-saves
cp ash.toml my-run.toml
BOF3_SAVE_DIR="$PWD/nightfall-saves" ./bof3-enhanced --config my-run.toml --disc "/path/to/game.cue"
```

On Windows use PowerShell in a folder containing the game executable and extracted profiles.

```powershell
New-Item -ItemType Directory -Force nightfall-saves
$env:BOF3_SAVE_DIR = "$PWD\nightfall-saves"
Copy-Item ash.toml my-run.toml
.\bof3-enhanced.exe --config my-run.toml --disc "D:\Games\game.cue"
```

## Choose a pact

| Profile | Draw                                                                                                               | Starting charm                                                                                                     |
| ------- | ------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------ |
| Ash     | Trade cash for experience. Phoenix Debt grants 250% EXP plus eight but cuts cash to 40%.                           | Risk adds 25 points to the EXP rate if a living ally has at most half HP. Otherwise the cash rate loses 10 points. |
| Gilt    | Trade levels for cash. Widow's Mint grants triple cash plus ten at half EXP.                                       | Rush adds 35 points to EXP within three turns and always costs 15 points of cash rate.                             |
| Hollow  | Gamble on extremes. Bone Dice can cost three quarters of your cash reward. Midnight Sun raises both rates to 250%. | Mercy adds 25 cash points with no fallen ally. Otherwise it costs 10 EXP points.                                   |
| Eclipse | The script drafts both path and charm from your seed.                                                              | Look in the Expedition menu after launch.                                                                          |

Each path has three regular relics and a rare fourth draw on one in eight rolls. The seed, area,
encounter and battle count determine your draw. Each relic lasts for that victory only. A quick win
within three turns also grants two EXP and three Zenny on positive pools. Effects apply before the
game splits rewards. Existing inventory and banked cash stay untouched. This is a reward randomizer.
It keeps story progression, maps and enemy placements.

The Expedition panel shows the last relic and lets you change path, charm or relic activation for
this session. To start another run, change the seed in a fresh copy or use Luau 0.750 to draft
another profile. The optional third argument chooses a charm from 0 (none) through 3 (Mercy).

```sh
luau scripts/main.luau -a eclipse 83017 > my-run.toml
```

To stack with Ember HD, copy only the four lines beginning with `[expedition]` through `charm` into
a fresh copy of the Ember profile. Select Nightfall under Display → Screen Filters if you want the
darker palette. Luau runs when generating the profile. Enhanced uses native battle callbacks at
runtime.
