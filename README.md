# Breath of Fire III Enhanced language and theme packs

Source for the menu languages and overlay themes of *Breath of Fire III* Enhanced. Enhanced ships
13 menu languages and six overlay themes as two bundled data archives; modders and developers build
them here.

**No game data is included.** Bring your own USA disc. This is a fan project, not affiliated with
or endorsed by Capcom. *Breath of Fire* is a Capcom trademark.

[Enhanced desktop releases](https://github.com/raulcorreia7/bof3-downloads/releases) ·
[Changelog](CHANGELOG.md)

| Bundle                                   | What it holds                                                                                    |
| ---------------------------------------- | ------------------------------------------------------------------------------------------------ |
| [Overlay themes](themes/README.md)       | Six palettes: Black Lantern, Lagoon, Solstice, Orchid, Christmas, 30th Anniversary               |
| [Overlay languages](locales/README.md)   | 13 catalogs in Gameplay → Language, with regional fonts where needed                             |
| Mod API v1 script packs (`packs/`)       | Nine Luau v1 packs: Battle Chain, Elite Affixes, Field Triage, Haptic Feedback, Master Guard, Second Wind, Seeded Remix, Shared Training, Tactical Hard Mode |

[Play with the optional Remaster](docs/remaster.md) for 2× graphics,
clearer text and playback filters. Build the kit with `python3 build.py dist --remaster`.

## Build

Python 3.11 or newer builds both bundles and runs the checks:

```sh
python3 build.py dist
python3 test_packs.py dist
python3 test_locales.py
python3 test_remaster.py
```

[Build and verify the packs](docs/building.md) explains each check.

## License

MIT; see [LICENSE](LICENSE). Language packs with extra glyphs carry their font licenses
(SIL Open Font License) in `assets/FONT-LICENSE.txt`.
