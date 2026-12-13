# Overlay languages

Choose **Game → Language** below Resume in Enhanced. Auto follows the system language and region.
Keep the included `languages/` folder next to the executable. No download is needed. A language
manually enabled in **Game → Mods** overrides the bundled selection until you disable it.

| Language | Pack ID | Catalog |
| --- | --- | --- |
| English Reference | `locale-en` | [en](en/assets/localization.toml) |
| Português (Portugal) | `locale-pt-pt` | [pt-PT](pt-PT/assets/localization.toml) |
| Português (Brasil) | `locale-pt-br` | [pt-BR](pt-BR/assets/localization.toml) |
| Deutsch (Deutschland) | `locale-de-de` | [de-DE](de-DE/assets/localization.toml) |
| Français (France) | `locale-fr-fr` | [fr-FR](fr-FR/assets/localization.toml) |
| Italiano (Italia) | `locale-it-it` | [it-IT](it-IT/assets/localization.toml) |
| Español (España) | `locale-es-es` | [es-ES](es-ES/assets/localization.toml) |
| Russkiy (Russia) | `locale-ru-ru` | [ru-RU](ru-RU/assets/localization.toml) |
| Polski (Polska) | `locale-pl-pl` | [pl-PL](pl-PL/assets/localization.toml) |
| Nihongo (Japan) | `locale-ja-jp` | [ja-JP](ja-JP/assets/localization.toml) |
| Zhongwen (China, Simplified) | `locale-zh-cn` | [zh-CN](zh-CN/assets/localization.toml) |
| Zhongwen (Taiwan, Traditional) | `locale-zh-tw` | [zh-TW](zh-TW/assets/localization.toml) |
| Hangugeo (South Korea) | `locale-ko-kr` | [ko-KR](ko-KR/assets/localization.toml) |

These 339 keys cover the title shortcut, settings, search and navigation. The original game dialogue
comes from your disc. Diagnostic messages, some actions and user-created mod text can remain in English.

## Localize a menu

1. Start with the English catalog. Keep identifiers, option tokens and command-line flags intact.
   Describe the action in the terms players use on the target platform. Check actual controls,
   including the difference between selecting a radial wedge and changing a save slot.
2. Keep short labels distinct. Try the menu at a small window size with a keyboard and controller.
   Use native punctuation and accents. Keep brand names and technical filter names recognizable.
3. Put the UTF-8 catalog in `assets/localization.toml`. For additional glyphs, run
   `uv run --script tools/locale_font.py` with the font versions documented in the generator. Check
   the regional face, include the OFL notice and declare `font = "assets/localization.hex"`.
4. Run `python3 test_locales.py` for keys, configuration tokens, glyph coverage and archive checks.
   Review the result with a speaker of the target variety before marking the locale final.
