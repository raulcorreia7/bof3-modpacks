# Overlay and game languages

Choose **Gameplay > Language** in the Enhanced menu. **Auto** follows your system language and
region. Install the optional bundle of 13 catalogs as `languages/languages.pk4` beside the Enhanced
executable. A `localization.toml` or modular `localization/` folder beside your settings file
overrides the selected language entry by entry and hot-reloads while playing.

| Language | Bundle entry | Catalog |
| --- | --- | --- |
| English Reference | `locale-en` | [en](en/assets/localization.toml) |
| PT Portugal | `locale-pt-pt` | [pt-PT](pt-PT/assets/localization.toml) |
| PT Brasil | `locale-pt-br` | [pt-BR](pt-BR/assets/localization.toml) |
| Deutsch | `locale-de-de` | [de-DE](de-DE/assets/localization.toml) |
| Français | `locale-fr-fr` | [fr-FR](fr-FR/assets/localization.toml) |
| Italiano (Italia) | `locale-it-it` | [it-IT](it-IT/assets/localization.toml) |
| Español | `locale-es-es` | [es-ES](es-ES/assets/localization.toml) |
| Русский (Russia) | `locale-ru-ru` | [ru-RU](ru-RU/assets/localization.toml) |
| Polski (Polska) | `locale-pl-pl` | [pl-PL](pl-PL/assets/localization.toml) |
| 日本語 (Japan) | `locale-ja-jp` | [ja-JP](ja-JP/assets/localization.toml) |
| 中文 (简体) | `locale-zh-cn` | [zh-CN](zh-CN/assets/localization.toml) |
| 中文 (繁體) | `locale-zh-tw` | [zh-TW](zh-TW/assets/localization.toml) |
| 한국어 | `locale-ko-kr` | [ko-KR](ko-KR/assets/localization.toml) |

These catalogs cover the title shortcut, settings, scaling presets, touch controls, updater prompts,
search, and navigation with natural, player-friendly wording. Original game dialogue comes from your
own disc.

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
2001 PC port (`ZH-CN`, `ZH-TW`) can build a personal `bof3-locale-<lang>.pk4` pack locally with
Enhanced's `tools/import_localization.py` (pure Python standard library, zero external image
libraries):

```sh
python3 tools/import_localization.py --source "$HOME/my-regional-text" --region DE --lang de-DE --reference "$HOME/bof3-translations" --out "$HOME/bof3-locale-de-de.pk4"
```

Never commit copyrighted retail scripts, extracted disc dumps, or PC-port text files to this
repository.

## Localize a menu catalog

1. Start from `en/assets/localization.toml`. Keep CLI flags, `[section]` names, and `snake_case`
   config tokens untouched.
2. Keep short labels distinct and test the menu in a small window with both keyboard and controller.
   Use native punctuation, accents, and everyday player terms.
3. Save the UTF-8 catalog as `locales/<lang>/assets/localization.toml` (the build packs it at
   `assets/localizations/<code>.toml`). When adding characters to `ja-JP`, `zh-CN`, `zh-TW`, `ko-KR`,
   `ru-RU`, or `pl-PL`, regenerate bitmap glyphs with `uv run --script tools/locale_font.py` and
   keep the OFL notice in `assets/FONT-LICENSE.txt`.
4. Run `python3 test_locales.py` to check key parity, config tokens, glyph coverage, and archive
   reproducibility.

## License

MITNC-1.0, copyright (c) 2026 Raúl Correia and BOF3 contributors; the full text is `LICENSE` in
the bof3-modpacks source. Languages with bundled bitmap glyphs carry their font license in
`assets/FONT-LICENSE.txt`.
