# Overlay languages

Choose **Gameplay → Language** in the Enhanced menu. Auto follows the system language and region.
Install the optional bundle of 13 catalogs as `languages/languages.pk4` beside the Enhanced
executable. Use the language selector to switch catalogs. A `localization.toml` beside your
settings file overrides the selected language entry by entry.

| Language | Bundle entry | Catalog |
| --- | --- | --- |
| English Reference | `locale-en` | [en](en/assets/localization.toml) |
| PT Portugal | `locale-pt-pt` | [pt-PT](pt-PT/assets/localization.toml) |
| PT Brasil | `locale-pt-br` | [pt-BR](pt-BR/assets/localization.toml) |
| Deutsch | `locale-de-de` | [de-DE](de-DE/assets/localization.toml) |
| Français | `locale-fr-fr` | [fr-FR](fr-FR/assets/localization.toml) |
| Italiano (Italia) | `locale-it-it` | [it-IT](it-IT/assets/localization.toml) |
| Español | `locale-es-es` | [es-ES](es-ES/assets/localization.toml) |
| Russkiy (Russia) | `locale-ru-ru` | [ru-RU](ru-RU/assets/localization.toml) |
| Polski (Polska) | `locale-pl-pl` | [pl-PL](pl-PL/assets/localization.toml) |
| Nihongo (Japan) | `locale-ja-jp` | [ja-JP](ja-JP/assets/localization.toml) |
| Zhongwen (Hans) | `locale-zh-cn` | [zh-CN](zh-CN/assets/localization.toml) |
| Zhongwen (Hant) | `locale-zh-tw` | [zh-TW](zh-TW/assets/localization.toml) |
| Hangugeo | `locale-ko-kr` | [ko-KR](ko-KR/assets/localization.toml) |

These keys cover the title shortcut, settings, search and navigation. The original game dialogue
comes from your disc. Diagnostic messages, some actions and user-created mod text can remain in English.

## Localize a menu

1. Start with the English catalog. Keep identifiers, option tokens and command-line flags intact.
   Describe the action in the terms players use on the target platform. Check actual controls,
   including the difference between selecting a radial wedge and changing a save slot.
2. Keep short labels distinct. Try the menu at a small window size with a keyboard and controller.
   Use native punctuation and accents. Keep brand names and technical filter names recognizable.
3. Put the UTF-8 catalog in this folder's `assets/localization.toml` (the build assembles it into
   the bundle at `assets/localizations/<code>.toml`). For additional glyphs, run
   `uv run --script tools/locale_font.py` with the font versions documented in the generator. Check
   the regional face, include the OFL notice as `assets/FONT-LICENSE.txt`, and add the locale to
   `FONT_LOCALES` in `../build.py`.
4. Run `python3 test_locales.py` for keys, configuration tokens, glyph coverage and archive checks.
   Review the result with a speaker of the target variety before marking the locale final.

## License

MITNC-1.0, copyright (c) 2026 Raúl Correia and BOF3 contributors; the full text is `LICENSE`
in the bof3-modpacks source. Languages with extra glyphs carry their font license in
`assets/FONT-LICENSE.txt`.
