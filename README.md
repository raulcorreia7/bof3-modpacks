# Breath of Fire III Enhanced mods

Source for the optional packs of *Breath of Fire III* Enhanced: display profiles, overlay themes,
menu languages and gameplay scripts. Players get the finished packs from the public releases;
modders and developers build them here. Enhanced RC3 includes 13 menu languages and 19 optional
packs.

[Enhanced desktop releases](https://github.com/raulcorreia7/bof3-downloads/releases) ·
[Mod pack releases](https://github.com/raulcorreia7/bof3-mods/releases) · [Changelog](CHANGELOG.md)

## Gamers

Use your own USA game disc. In Enhanced desktop, pause and open **Game → Mod Store**, select
**Refresh Catalog**, install a pack, then enable it in **Game → Mods**.
[Install and play with packs](docs/install.md) covers manual installs, single runs and save states.

### Choose what to change

| Pack                                         | What to expect                                                            |
| -------------------------------------------- | ------------------------------------------------------------------------- |
| [Ember HD](ember-hd/README.md)               | Five display profiles, from Light to 4× rendering with glow or sharpening |
| [Overlay themes](themes/README.md)           | Black Lantern, Lagoon, Solstice, Orchid, Christmas and 30th Anniversary   |
| [Overlay languages](locales/README.md)       | 13 catalogs in Game → Language, with regional fonts where needed          |
| [Nightfall](nightfall/README.md)             | Seeded roads, vows, elite encounters and escalating rewards               |
| [Teepo Scout](teepo/README.md)               | Field tips and post-battle advice                                         |
| [Auto Battle](auto-battle/README.md)         | Auto at eligible random-battle command menus                              |
| [Second Wind](second-wind/README.md)         | Party recovery after victory                                              |
| [Bounty](bounty/README.md)                   | Extra EXP and Zenny at victory                                            |
| [Shared Training](shared-training/README.md) | Offset the EXP split for surviving allies                                 |
| [Field Triage](field-triage/README.md)       | Recover after a casualty or a long fight with widespread injuries         |
| [Wildcard](wildcard/README.md)               | Roll for a reward or setback based on how you fight                       |

## Modders

A pack is a PK4 (a ZIP archive) with a `mod.toml` manifest and one payload: a display profile, an
overlay theme, a language catalog or a gameplay script in strict Luau.

- [Make a pack](docs/making-packs.md): which payload does each pack type use, and how do I write a
  gameplay callback?
- [Round Scout](sdk/README.md): a strict Luau starter with the [v1 types](sdk/api.luau) and a test.
- The Enhanced download includes the format reference in `docs/packs.md` and the hook reference in
  `docs/plugin-luau.md`.

## Developers

Build every pack and run the pack, locale and catalog checks:

```sh
python3 build.py luau dist/rc3
python3 test_packs.py luau dist/rc3
python3 test_locales.py
python3 -m unittest -v test_catalog
```

[Build and verify the packs](docs/building.md) explains each check, the Mod Store catalog and the
gameplay replay check.

## Requirements

Players need Enhanced desktop and their USA disc. Building needs Python 3.11 or newer and Luau 0.750
(`luau` and `luau-analyze`). See [Build and verify the packs](docs/building.md#requirements).

## Docs

- [Install and play with packs](docs/install.md): how do I install, toggle and test packs?
- [Make a pack](docs/making-packs.md): how do I lay out a PK4 and write a Luau callback?
- [Build and verify the packs](docs/building.md): how do I build, test and publish the catalog?
- [Changelog](CHANGELOG.md): what changed in each release?
- Each pack folder has a `README.md` that ships inside its PK4.

## License

This repository is private. Language packs with extra glyphs carry their font licenses.
