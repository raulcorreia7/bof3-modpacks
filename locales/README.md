# Overlay and game languages

**Category:** `language` · **Tags:** `localization`, `fonts`, `text` · **Conflicts:** none · **Preview:** [BOF3 Modern Font & UI](https://raulcorreia7.github.io/bof3-previews/?view=tracks&track=modern-font)

Choose **System > Language & Packs > Language** in the Enhanced menu. **Auto** follows your system language and
region. Install the optional bundle of 13 catalogs as `languages/languages.zip` beside the Enhanced
executable. A `localization.toml` or modular `localization/` folder beside your settings file
overrides the selected language entry by entry and hot-reloads while playing.

| Language | Bundle entry | UI catalog | Game data catalog |
| --- | --- | --- | --- |
| English Reference | `locale-en` | [en](en/assets/localization.toml) | [game_data.toml](en/assets/game_data.toml) |
| PT Portugal | `locale-pt-pt` | [pt-PT](pt-PT/assets/localization.toml) | [game_data.toml](pt-PT/assets/game_data.toml) |
| PT Brasil | `locale-pt-br` | [pt-BR](pt-BR/assets/localization.toml) | [game_data.toml](pt-BR/assets/game_data.toml) |
| Deutsch | `locale-de-de` | [de-DE](de-DE/assets/localization.toml) | [game_data.toml](de-DE/assets/game_data.toml) |
| Français | `locale-fr-fr` | [fr-FR](fr-FR/assets/localization.toml) | [game_data.toml](fr-FR/assets/game_data.toml) |
| Italiano (Italia) | `locale-it-it` | [it-IT](it-IT/assets/localization.toml) | [game_data.toml](it-IT/assets/game_data.toml) |
| Español | `locale-es-es` | [es-ES](es-ES/assets/localization.toml) | [game_data.toml](es-ES/assets/game_data.toml) |
| Русский (Russia) | `locale-ru-ru` | [ru-RU](ru-RU/assets/localization.toml) | [game_data.toml](ru-RU/assets/game_data.toml) |
| Polski (Polska) | `locale-pl-pl` | [pl-PL](pl-PL/assets/localization.toml) | [game_data.toml](pl-PL/assets/game_data.toml) |
| 日本語 (Japan) | `locale-ja-jp` | [ja-JP](ja-JP/assets/localization.toml) | [game_data.toml](ja-JP/assets/game_data.toml) |
| 中文 (简体) | `locale-zh-cn` | [zh-CN](zh-CN/assets/localization.toml) | [game_data.toml](zh-CN/assets/game_data.toml) |
| 中文 (繁體) | `locale-zh-tw` | [zh-TW](zh-TW/assets/localization.toml) | [game_data.toml](zh-TW/assets/game_data.toml) |
| 한국어 | `locale-ko-kr` | [ko-KR](ko-KR/assets/localization.toml) | [game_data.toml](ko-KR/assets/game_data.toml) |

Each language has 1,296 interface entries and 2,094 game data entries. The bundle includes title
and settings labels, help, choices, navigation, touch controls, menu/shop/battle/config/name-entry
labels, stat and header captions, and damage popups. Game data covers characters, masters, areas,
vital items, items, weapons, armor, accessories, abilities, enemy names, functional descriptions,
dragon gene names and descriptions, shared menu/shop/battle system prompts, save-card titles, and
credit role headings. Story dialogue and personal credit names remain disc or private-pack only.

Run `make build` to produce `build/packs/languages.zip`. Enhanced can select an installed language
for one session with `--lang fr-FR`.

![BOF3 localization coverage](../docs/assets/localization_coverage.svg)

## Full-game colloquial translation workflow

Start from [game_terms.toml](game_terms.toml) or export your own private US disc workspace with:

```sh
bof3-enhanced --disc "$disc" --export-text "$HOME/bof3-translations"
```

The exporter creates modular TOML files (`ui.toml`, `items.toml`, `equipment.toml`,
`abilities.toml`, `characters.toml`, `enemies.toml`, `masters.toml`, `areas.toml`,
`battle_messages.toml`, `dialogue/<area>.toml`, and `credits.toml`) with `# source:` comments and
`# controls:` hints. Drop translated files into `localization/` beside your settings file to preview
changes live without restarting.

Write natural, colloquial phrasing that fits each character and UI box instead of literal word-for-word
translation. Keep identifiers, option tokens, CLI flags, and control codes (`{WAIT}`, `{PAUSE}`,
`{NL}`, `{COLOR:xx}`, `{NAME}`, `{PAGE}`, `{END}`) intact and in order.

## Importing official regional discs or PC-port text

Users who own official regional PS1/PSP releases (`US`, `UK`, `DE`, `FR`, `ES`, `IT`, `JP`) or the
2001 PC port (`ZH-CN`, `ZH-TW`) can build a personal `bof3-locale-<lang>.zip` pack locally with
Enhanced's `tools/l10n_tool.py import`. Use extracted UTF-8 tables for translations. The raw
disc check reads metadata only. The built-in export layout currently covers the US PS1 disc.

For a small test pack, save the following as `$HOME/my-regional-text/ui.toml` outside the repository.

```toml
version = 1
[strings]
"title.settings" = "Optionen"
"submenu.touch.label" = "Touch-Eingabe"
```

From the Enhanced source directory, build a personal German pack with the following command.

```sh
python3 tools/l10n_tool.py import --source "$HOME/my-regional-text" --region DE --lang de-DE --reference "$HOME/bof3-translations" --out "$HOME/bof3-locale-de-de.zip"
```

Install this example under `languages/` in a separate test profile and select German. To translate
the game, copy the modular tables you want to edit into the source directory. Keep the original
export as `--reference` for control and format checks. Treat the resulting pack as private.

Never commit copyrighted retail scripts, extracted disc dumps, or PC-port text files to this
repository.

## Localize a menu catalog

1. Start from `en/assets/localization.toml`. Keep CLI flags, `[section]` names, and `snake_case`
   config tokens untouched.
2. Keep short labels distinct and test the menu in a small window with both keyboard and controller.
   Use native punctuation, accents, and everyday player terms.
3. Save the UTF-8 catalog as `locales/<lang>/assets/localization.toml` (the build packs it at
   `assets/localizations/<code>.toml`). When adding characters to `ja-JP`, `zh-CN`, `zh-TW`, `ko-KR`,
   `ru-RU`, or `pl-PL`, regenerate bitmap glyphs with `python3 tools/locale_font.py` (pure Python
   stdlib plus `libfreetype.so.6`, zero Pillow) and keep the OFL notice in `assets/FONT-LICENSE.txt`.
4. Run `python3 tests/test_locales.py` to check key parity, config tokens, glyph coverage, and
   archive reproducibility.

## License

MITNC-1.0, copyright (c) 2026 Raúl Correia and BOF3 contributors; the full text is `LICENSE` in
the bof3-modpacks source. Languages with bundled bitmap glyphs carry their font license in
`assets/FONT-LICENSE.txt`.
