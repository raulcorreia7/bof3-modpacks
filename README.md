# Enhanced mod packs

Download [the packs](https://github.com/raulcorreia7/bof3-modpacks/releases) separately from
[Enhanced](https://github.com/raulcorreia7/bof3-port/releases). You need your own US disc and a
compatible Enhanced build. Classic ignores these packs.

- [Ember HD](ember-hd/README.md) includes HD, Light and Comfort profiles.
- [Nightfall](nightfall/README.md) adds an optional seeded battle reward challenge.

Extract a PK4 as a ZIP and copy the chosen TOML profile to a writable folder. Launch Enhanced with
`--config` pointing to that copy. Start without it to use your usual settings. Use a separate save
directory for Nightfall. Changing profiles does not undo rewards already saved.

## Build from source

Use Python 3.11 or newer and Luau 0.750. Run `python3 build.py luau dist`. The build checks every
generated profile against the committed copy. Files in each ZIP use a stable order and fixed
timestamp. No extracted game assets or interpreter ship with these packs.
