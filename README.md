# Enhanced mod packs

Download [the packs](https://github.com/raulcorreia7/bof3-modpacks/releases) separately from
[Enhanced](https://github.com/raulcorreia7/bof3-port/releases). You need your own US disc and a
compatible Enhanced build.

- [Ember HD](ember-hd/README.md) includes HD, Light, Comfort and Aurora profiles.
- [Nightfall](nightfall/README.md) adds seeded combat roles, a hunt and scripted victory rewards.
- [Teepo scout](teepo/README.md) gives advice during random encounters in both eras.

Extract a PK4 as a ZIP and copy the chosen TOML profile to a writable folder. Use `--config` for
Ember or Nightfall. Add `--teepo-pack` to either launch or use it alone. For example,

```sh
bof3-enhanced "/path/to/game.cue" --config aurora.toml --teepo-pack teepo.toml
```

Omit both flags to return to your usual settings. Use a separate save directory for Nightfall.
Changing profiles does not undo rewards already saved.

## Build from source

Use Python 3.11 or newer and Luau 0.750. Run `python3 build.py luau dist`. The build checks every
generated profile against the committed copy. Files in each ZIP use a stable order and fixed
timestamp. No extracted game assets or interpreter ship with these packs.
