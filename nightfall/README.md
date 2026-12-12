# Nightfall

Nightfall offers a portable Luau plugin and a separate set of Expedition profiles. Pick one launch
method. Keep a separate save directory. Earned EXP and Zenny persist in normal saves.

## Portable plugin for Enhanced

On Enhanced desktop RC1, copy the PK4 into `mods/` beside the executable. Open Game → Mods
to enable Nightfall or use `--mod nightfall --victory-seed 42` to try one run. For direct
launches on builds with the Luau v1 API, select the script explicitly when mounting the pack.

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

The session message names your road and any optional vow. Pick the seed before launch. The road
applies automatically whenever you meet its condition. A trade must leave at least one point in
the source reward and enough space for the entire gain in the destination.

| Seed | Road | Condition | Change to this payout |
| --- | --- | --- | --- |
| 42 | Ash | Win within three rounds | +6 EXP for 2 Zenny |
| 43 | Gilt | Everyone above half HP | +8 Zenny for 2 EXP |
| 44 | Hollow | Exactly one wounded survivor and no fallen allies | +8 EXP and +8 Zenny |

### Choose a vow

Try seed **53** for Hollow with Red Tide. Keep exactly one ally wounded and finish in three rounds.
You can earn the Hollow bonus, the Red Tide bonus and Last Light together. A wounded ally is alive
and at half HP or less. The game checks health at victory, before any healing.

| Ash | Gilt | Hollow | Vow | Condition for the bonus |
| ---: | ---: | ---: | --- | --- |
| 42 | 43 | 44 | Open road | Play without a vow |
| 45 | 46 | 47 | Lone Wolf | Win with a one-member roster and no fallen ally |
| 48 | 49 | 50 | Duel | Defeat a one-enemy roster within three rounds |
| 51 | 52 | 53 | Red Tide | Win within three rounds with exactly one wounded ally and nobody fallen |
| 54 | 55 | 56 | Unbroken | Meet the rotating story pact with everyone above half HP |
| 57 | 58 | 59 | Hourglass | Win on round three with nobody fallen |
| 60 | 61 | 62 | Pilgrim | Win in round four or later with nobody fallen |

Add 21 to a seed to keep its road and vow while changing the mix of omens and events. Each
successful vow adds **9 EXP and 6 Zenny**, plus one of each per tier. A tier is twelve battles on
the save's battle counter, with a maximum of eight tiers at 96 battles. Loading an established
save picks up its existing count.

Lone Wolf and Duel require a host reporting `party_count` and `enemy_count`, respectively. Fallen
participants still count. A lone survivor in a three-person party cannot earn Lone Wolf. Duel checks
the size of the enemy roster. The API cannot verify which targets an attack hit or whether you
used single-target skills. These challenges never remove party members or block story battles.

### Read the signs

- **Area omen.** Each new area shows a seeded objective and payout. Cinder Wake rewards short
  fights. Long Vigil pays for reaching round four. In rare Black Lantern areas, win within three
  rounds with exactly one wounded ally and no fallen allies for 15 EXP and 25 Zenny.
- **Story pact.** Every paid victory checks one of the [six objectives below](#story-pacts).
  The plugin reports the result at victory. Last Light adds five EXP per wounded survivor and
  three Zenny when at least one ally is wounded and everyone survives.
- **Elite bounty.** Scripted encounters and one in five field battle counter values offer a bounty.
  Win in three rounds or fewer with everyone alive to earn 12 EXP and 12 Zenny, plus 3 EXP and
  4 Zenny per tier. At tier eight the bounty is worth 36 EXP and 44 Zenny.
- **Moonwell.** Look for this tag beside the area omen. Finish a paid battle with a wounded
  ally and nobody fallen to request party HP and AP restoration. A successful Pilgrim vow can
  trigger the same effect outside a Moonwell. The host must grant `restore_party` permission.
  A shrine is an area rule. There is no map object to find or interact with.

### Watch for events

From battle six onward, the seed, area, encounter and saved battle counter select one of nineteen
outcomes. Nine can trigger the following effects. The other ten leave the usual rewards alone.
You can repeat a fight from the same state to try a different tactic.

| Event | Condition | Change to the payout |
| --- | --- | --- |
| Hidden spring | At least one wounded ally and nobody fallen | Request the same healing as a Moonwell |
| Blood Rose | Exactly one wounded ally and nobody fallen | +16 EXP plus one per tier |
| Tollgate | Finish on round three | +24 Zenny plus one per tier |
| Mirror | Everyone above half HP | +5 EXP and +10 Zenny plus one Zenny per tier |
| Deep Vault | Reach round five with nobody fallen at victory | +18 EXP plus one per tier |
| Echo | Meet the rotating story pact | Collect the pact reward a second time |
| Ambush | Win on round one with nobody fallen | +30 Zenny |
| Blood Debt | Exactly one wounded ally and nobody fallen | Trade 4 Zenny for 15 EXP |
| Bone Mint | Everyone above half HP | Trade 3 EXP for 18 Zenny |

Effects stack. The final message gives the total EXP and Zenny changes before the party splits
EXP. Empty reward pools stay empty. Blood Debt and Bone Mint check the payout after other bonuses,
including the road trade. Missing an objective carries no additional cost. The display may condense
a long list of bonuses to fit the 96-character message limit.

The portable script leaves enemy stats, encounters, inventory and travel alone. Re-entering an
area restores the same omen for the same seed. No quest progress is stored between calls.
From the source directory, run `luau-analyze scripts/plugin.luau test_plugin.luau` and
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
