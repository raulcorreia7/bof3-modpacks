# Bounty

Earn extra EXP and Zenny at victory. A fight worth 40 EXP and 12 Zenny can grant another 40 EXP and
12 Zenny. A fight worth 1,500 EXP can grant 1,000 extra EXP.

## Play

Enhanced RC3 includes this pack.
Enable **Bounty** in **Game → Mods**. Use `--mod bounty` for an explicit launch selection.

Each positive reward grows separately, up to 9,999,999. Empty, negative and already capped rewards
stay as they are. When permissions allow it, the overlay shows the requested bonus. Enhanced
combines reward requests from all active scripts and caps the combined change. Turning Bounty off
stops future bonuses. Existing rewards stay in your save.

The base bonus itself grows as the road goes on: it doubles rewards early, adds half again from
battle 40, and doubles them again from battle 80 (triple the original award in total, still
subject to the host's per-pool cap).

## Hunt contracts

Starting from battle 12, scripted battles, groups of three or more enemies, and fights worth at
least 100 EXP or 100 Zenny get a contract if the fight pays a reward. The seed and area determine
the assignment. The battle-start overlay previews the goal using any encounter details available
at entry. Winning still earns the regular doubled payout when you miss a contract.

| Contract      | Goal                                          | Item         |
| ------------- | --------------------------------------------- | ------------ |
| Quick Capture | Win in 1–3 turns with no KOs                   | Vitamin      |
| Clean Sweep   | Keep everyone above half HP                    | Wisdom Seed  |
| Hold the Line | Win in 4+ turns with a wounded ally and no KOs | Healing Herb |

Contract rank rises every eight battles after battle 12 and by one for each enemy beyond
your party size, up to rank six (at least rank one once contracts start). A draw keyed to your
seed and fight can upgrade the contract to High-stakes when it lands below the rank plus two,
so higher ranks upgrade more often. Quick Capture and Clean Sweep tighten their turn limits,
and Hold the Line takes longer. A High-stakes contract always uses the tighter limits: two
turns for Quick Capture, four turns for Clean Sweep and five or more turns for Hold the Line;
from rank three they tighten once more, to one turn, three turns and six or more turns.

A successful High-stakes contract adds a premium over the base rate: 25% of each base reward
at rank one, doubling per rank to 50%, 100%, 200%, 400% and 800% at rank six. The regular
Bounty bonus and premium share the +1,000 per-pool cap. The contract also requests a Panacea.

The victory overlay records whether you met the goal. The host can award at most one script
consumable per victory, and the item needs room in its inventory stack.

## Check the source

From the `bounty` source directory, run with Luau 0.750.

```sh
luau-analyze --mode=strict scripts/plugin.luau test_plugin.luau
luau test_plugin.luau
```

## License

MIT, copyright (c) 2026 Raúl Correia and BOF3 contributors; the full text is `LICENSE` in the
bof3-modpacks source.
