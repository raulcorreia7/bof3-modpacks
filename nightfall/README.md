# Nightfall

Pick a seeded road, then change how you fight to earn its rewards. Nightfall announces area omens
and scores the party's battle result through Enhanced's Luau v1 hooks.

Install `bof3-nightfall.pk4` through **Game → Mod Store** or copy it to `mods/` next to Enhanced.
Enable **Nightfall** in **Game → Mods**. Use a separate save folder. EXP and Zenny earned while the
pack is active persist in normal game saves.

To try a particular road and vow for one run, pass a seed when launching Enhanced. Replace the disc
and executable paths in this example.

```sh
mkdir -p nightfall-saves
BOF3_SAVE_DIR="$PWD/nightfall-saves" ./bof3-enhanced "/path/to/game.cue" \
  --mod nightfall --victory-seed 53
```

## Pick a road

The session message names your road and any optional vow. Pick the seed before launch. The road
applies automatically whenever you meet its condition. A trade must leave at least one point in the
source reward and enough space for the entire gain in the destination.

| Seed | Road   | Condition                                         | Change to this payout |
| ---- | ------ | ------------------------------------------------- | --------------------- |
| 42   | Ash    | Win within three rounds                           | +6 EXP for 2 Zenny    |
| 43   | Gilt   | Everyone above half HP                            | +8 Zenny for 2 EXP    |
| 44   | Hollow | Exactly one wounded survivor and no fallen allies | +8 EXP and +8 Zenny   |

## Choose a vow

Try seed **53** for Hollow with Red Tide. Keep exactly one ally wounded and finish in three rounds.
You can earn the Hollow bonus, the Red Tide bonus and Last Light together. A wounded ally is alive
and at half HP or less. The game checks health at victory, before any healing.

| Ash | Gilt | Hollow | Vow       | Condition for the bonus                                                 |
| --: | ---: | -----: | --------- | ----------------------------------------------------------------------- |
|  42 |   43 |     44 | Open road | Play without a vow                                                      |
|  45 |   46 |     47 | Lone Wolf | Win with a one-member roster and no fallen ally                         |
|  48 |   49 |     50 | Duel      | Defeat a one-enemy roster within three rounds                           |
|  51 |   52 |     53 | Red Tide  | Win within three rounds with exactly one wounded ally and nobody fallen |
|  54 |   55 |     56 | Unbroken  | Meet the rotating story pact with everyone above half HP                |
|  57 |   58 |     59 | Hourglass | Win on round three with nobody fallen                                   |
|  60 |   61 |     62 | Pilgrim   | Win in round four or later with nobody fallen                           |

Add 21 to a seed to keep its road and vow while changing the mix of omens and events. Each
successful vow adds **9 EXP and 6 Zenny**, plus one of each per tier. A tier is twelve battles on
the save's battle counter, with a maximum of eight tiers at 96 battles. Loading an established save
picks up its existing count.

Lone Wolf and Duel require a host reporting `party_count` and `enemy_count`, respectively. Fallen
participants still count. A lone survivor in a three-person party cannot earn Lone Wolf. Duel checks
the size of the enemy roster. The API cannot verify which targets an attack hit or whether you used
single-target skills. These challenges never remove party members or block story battles.

## Read the signs

- **Area omen.** On area entry, Nightfall shows a seeded objective and payout. Cinder Wake rewards
  short fights. Long Vigil pays for reaching round four. A rare Black Lantern omen puts your
  story pact reward at stake.
- **Story pact.** Every paid victory checks one of the [six objectives below](#story-pacts). The
  plugin reports the result at victory. Last Light adds five EXP per wounded survivor and three
  Zenny when at least one ally is wounded and everyone survives.
- **Elite bounty.** Scripted encounters and one in five field battle counter values offer a bounty.
  Win in three rounds or fewer with everyone alive to earn 12 EXP and 12 Zenny, plus 3 EXP and 4
  Zenny per tier. At tier eight the bounty is worth 36 EXP and 44 Zenny.
- **Moonwell.** Look for this tag beside the area omen. Finish a paid battle with a wounded ally and
  nobody fallen to request party HP and AP restoration. A successful Pilgrim vow can trigger the
  same effect outside a Moonwell. The host must grant `restore_party` permission. The rule applies
  automatically in qualifying areas.

### Black Lantern

Meet the current pact to put its bonus into the wager. A clean party takes the whole bonus in
Zenny. Exactly one wounded ally with nobody fallen converts it all to EXP. Two or more wounded
allies or any fallen ally forfeit the pact bonus. Hold Fast's usual 5 EXP and 8 Zenny becomes
13 EXP or 13 Zenny. Losing the wager costs only the pact bonus.

The wager needs both base reward pools. If the destination cannot hold the full converted bonus,
the pact keeps its usual split. Echo cannot double a pact under the Black Lantern. Health is
checked at victory before Moonwell healing.

## Watch for events

From battle six onward, the seed, area, encounter and saved battle counter select one of nineteen
outcomes. Nine can trigger the following effects. The other ten leave the usual rewards alone. You
can repeat a fight from the same state to try a different tactic.

| Event         | Condition                                      | Change to the payout                         |
| ------------- | ---------------------------------------------- | -------------------------------------------- |
| Hidden spring | At least one wounded ally and nobody fallen    | Request the same healing as a Moonwell       |
| Blood Rose    | Exactly one wounded ally and nobody fallen     | +16 EXP plus one per tier                    |
| Tollgate      | Finish on round three                          | +24 Zenny plus one per tier                  |
| Mirror        | Everyone above half HP                         | +5 EXP and +10 Zenny plus one Zenny per tier |
| Deep Vault    | Reach round five with nobody fallen at victory | +18 EXP plus one per tier                    |
| Echo          | Meet the pact outside a Black Lantern area    | Collect the pact reward a second time        |
| Ambush        | Win on round one with nobody fallen            | +30 Zenny                                    |
| Blood Debt    | Exactly one wounded ally and nobody fallen     | Trade 4 Zenny for 15 EXP                     |
| Bone Mint     | Everyone above half HP                         | Trade 3 EXP for 18 Zenny                     |

The final message gives the total EXP and Zenny changes before the party splits EXP. Empty reward
pools stay empty. Blood Debt and Bone Mint check the payout after other bonuses, including the road
trade. The display may condense a long list of bonuses to fit the 96-character message limit.

Re-entering an area restores the same omen for the same seed. Nightfall derives the results from the
current snapshot and battle counter, so it can reproduce an objective after a save restore.

## Story pacts

The seed, area and battle counter select a pact for each paid victory. The victory notice shows
whether you met its goal and what it contributed to the payout.

| Pact       | Finish the fight with                | EXP | Zenny |
| ---------- | ------------------------------------ | --: | ----: |
| Swift Fang | Victory in one or two rounds         |   8 |     4 |
| Hold Fast  | No fallen allies                     |   5 |     8 |
| Red Thread | A living ally at half HP or less     |   6 |     6 |
| Third Bell | Victory in rounds three through five |   9 |     5 |
| Dawn Guard | Everyone alive and above half HP     |   4 |    12 |
| Long Watch | Victory in round four or later       |   7 |    10 |

## Check the source

From the `nightfall` source directory, run with Luau 0.750.

```sh
luau-analyze --mode=strict scripts/plugin.luau test_plugin.luau
luau test_plugin.luau
```

The archive also carries the historical `ash.toml`, `gilt.toml`, `hollow.toml` and `eclipse.toml`
configurations for private development builds that included Expedition. The selectable Nightfall
pack uses `scripts/plugin.luau`. To regenerate the historical Eclipse configuration for a compatible
build, run `luau scripts/main.luau -a eclipse 83017` from the pack directory.
