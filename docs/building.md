# Build and verify the packs

Use Python 3.11 or newer from the repository root:

```sh
dprint check
make format-check
make lint
make check
```

`dprint check` checks Markdown formatting. `make format-check` and `make lint` run Ruff
(including McCabe `C901` max complexity 15) and the available Luau tools. Pack builds and unit
tests need only the Python standard library; Blender enables the optional tangent integration test.

`build.py` writes `languages.zip`, `brightmaps.zip`, and `widescreen-hud.zip` in parallel with
fixed ZIP timestamps and records `.build-stamp.json` to skip unchanged packs (pass `--force` to
rebuild). `make check` builds twice and compares the resulting archives byte for byte.

- `tests/test_packs.py`: checks manifests, schemas, and archive entries.
- `tests/test_locales.py`: checks catalog keys, tokens, and glyph coverage.
- `tests/test_widescreen_hud.py`: checks `WidescreenHUDLayout`, `schema = 1` themes, and PNG skins.
- `tests/test_texture_pack.py`: checks 4x capture preparation and selectable pack builds.
