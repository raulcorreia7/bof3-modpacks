# Build and verify the packs

Use Python 3.11 or newer. Run these commands from this repository's root.

```sh
make format-check
make lint
make check
```

The first two commands use Ruff and the available Luau tools. The pack build and unit tests
use the Python standard library. Blender enables the optional tangent integration check.

`build.py` writes the three shipped packs (`languages.zip`, `brightmaps.zip`, and
`widescreen-hud.zip`) in parallel with a stable print order and fixed ZIP timestamps. It records a
`.build-stamp.json` in the output directory and skips packs whose inputs and existing archive bytes
are unchanged; pass `--force` to rebuild every pack. `tests/test_packs.py` inspects the manifests,
declarative schemas, and archive entries. `tests/test_locales.py` checks catalog keys, configuration
tokens, and glyph coverage. `tests/test_widescreen_hud.py` validates the `WidescreenHUDLayout` and
`schema = 1` theme files and deterministic PNG skins. `tests/test_texture_pack.py` checks 4x capture
preparation, the canonical `schema_version = 1` texture profile, and selectable pack building. The
workflow builds twice and compares the resulting bytes.
