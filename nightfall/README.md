# Nightfall

Nightfall offers a portable Luau plugin and a separate set of Expedition profiles. Pick one launch
method. Keep a separate save directory. Earned EXP and Zenny persist in normal saves.

## Portable plugin for Enhanced

Use an Enhanced build with Luau plugin API v1. Select the script explicitly when mounting the pack.

```sh
mkdir -p nightfall-saves
BOF3_SAVE_DIR="$PWD/nightfall-saves" ./bof3-enhanced "/path/to/game.cue" \
  --pack bof3-nightfall.pk4 --plugin pack:scripts/plugin.luau --victory-seed 42
```

With the extracted pack, use `--plugin scripts/plugin.luau --victory-seed 42` instead of the two pack
arguments. On Windows, run from PowerShell in the folder containing the game executable and PK4.

```powershell
New-Item -ItemType Directory -Force nightfall-saves
$env:BOF3_SAVE_DIR = "$PWD\nightfall-saves"
.\bof3-enhanced.exe "D:\Games\game.cue" --pack bof3-nightfall.pk4 --plugin pack:scripts/plugin.luau --victory-seed 42
```

### Pick a road

The starting message names your road. Change the seed by three to keep the road and reroll
objectives. A trade only happens if it leaves at least one point in its source reward and the
destination can receive the entire gain.

| Seed example | Road | Condition | Change to this payout |
| --- | --- | --- | --- |
| 42 | Ash | Win within three rounds | +6 EXP for 2 Zenny |
| 43 | Gilt | Everyone above half HP | +8 Zenny for 2 EXP |
| 44 | Hollow | Exactly one wounded survivor and no fallen allies | +8 EXP and +8 Zenny |

### Read the signs

- **Area omen.** Each new area shows a seeded objective and payout. Cinder Wake rewards short
  fights. Long Vigil pays for reaching round four. In rare Black Lantern areas, win within three
  rounds with exactly one wounded ally and no fallen allies for 15 EXP and 25 Zenny.
- **Story pact.** Every paid victory checks one of the [six objectives below](#story-pacts).
  The plugin reports the result at victory. Last Light adds five EXP per wounded survivor and
  three Zenny when at least one ally is wounded and everyone survives.
- **Elite bounty.** Scripted encounters and one in five field battle counter values offer a bounty.
  Win in three rounds or fewer with everyone alive to earn another 12 EXP and 12 Zenny.
- **Settlement.** These effects stack. The final message gives the total EXP and Zenny changes
  before the party splits EXP. Empty reward pools stay empty. A wounded ally is alive and at
  half HP or less. Missing an objective carries no additional cost.

The portable script uses area messages and victory adjustments throughout the story. It leaves
enemy stats, encounters, inventory and travel alone. Re-entering an area restores the same omen
for the same seed. No quest progress is stored between calls. For contributor checks from the
source directory, run `luau-analyze scripts/plugin.luau test_plugin.luau` and
`luau test_plugin.luau`. The test file stays outside the PK4.

## Expedition profiles for modded Enhanced

The remaining sections describe the separate modded build with Expedition menus and equipment.
The portable plugin also uses the story pact table.

Your first paid victory draws a relic. The relic might buy you a level or leave you short of cash
for the next shop. Keep your party wounded for a bonus, race the third turn, or try to keep everyone
on their feet.

Use the modded Enhanced build with **Game → Expedition**, Blood Hunt and Luau support. Extract this PK4 as a ZIP. Keep your original save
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

## Story pacts

Every profile offers an optional objective from the opening battles through the end of the story.
Check the command hint or open **Game → Expedition** during battle. Finish the fight normally.
Missing a pact costs nothing. Winning one adds the following bonuses to positive reward pools.

| Pact | Finish the fight with | EXP | Zenny |
| --- | --- | ---: | ---: |
| Swift Fang | Victory in one or two rounds | 8 | 4 |
| Hold Fast | No fallen allies | 5 | 8 |
| Red Thread | A living ally at half HP or less | 6 | 6 |
| Third Bell | Victory in rounds three through five | 9 | 5 |
| Dawn Guard | Everyone alive and above half HP | 4 | 12 |
| Long Watch | Victory in round four or later | 7 | 10 |

Each battle advances the rotation. The seed and area offset the starting pact. Returning to the
same battle from the same save restores its objective. Changing areas can repeat a pact. The script
leaves encounters, travel and story flags alone. To play with Last Light alone, generate a profile
with the fourth argument `last-light`, for example `luau scripts/main.luau -a ash 42 1 last-light`.

**Last Light** stacks with a successful pact. It runs on a paid victory when combat roles are enabled and Luau is available.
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
Set `display_effect = "cool_shadows"` under `[video]` for the darker palette. The generator runs
outside the game. The embedded victory callback scores both story pacts and Last Light.
