# Overlay languages

Use **English Reference** or **Português (Portugal)** for supported Enhanced overlay text. Install a
language through **Game → Mod Store** or copy its PK4 next to the executable under `mods/`. Enable
it in **Game → Mods**. Switching languages leaves your theme, display profile and gameplay scripts
in place. Disabling the language restores your local catalog or Enhanced's built-in English.

| Pack                 | Pack ID        | Source catalog                                                |
| -------------------- | -------------- | ------------------------------------------------------------- |
| English Reference    | `locale-en`    | [English catalog](en/assets/localization.toml)                |
| Português (Portugal) | `locale-pt-pt` | [European Portuguese catalog](pt-PT/assets/localization.toml) |

The language packs cover supported Enhanced settings, menus, search and the title-screen Settings
shortcut. The game continues to use the original dialogue from your disc. Unicode text uses
Enhanced's existing glyph fallback.

## Translate the overlay

1. Copy the English catalog and translate its values. Keep `version = 1`, the quoted keys, and
   configuration tokens such as `video.widescreen` unchanged. Use single-line UTF-8 text.
1. Put the catalog in `assets/localization.toml` inside the PK4. It is a data payload. The manifest
   declares `localization = "assets/localization.toml"`.
1. Run `python3 test_locales.py` from the pack source repository root. It checks key coverage,
   Unicode, size limits and configuration tokens.

The RC2 English reference contains 325 keys from the Enhanced settings registry and overlay call
sites. Those keys include game fixes, random rolls, controller vibration, and radial hints. When the
hooks change, compare the exported English values as well as the key set, then update each
translation. Dynamic device names still come from the host.
