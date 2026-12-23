# Build and verify the packs

Use Python 3.11 or newer. Run these commands from this repository's root.

```sh
python3 build.py dist
python3 tests/test_packs.py dist
python3 -m unittest discover -s tests
```

`build.py` writes the three shipped packs (`languages.pk4`, `brightmaps.pk4`, and
`widescreen-hud.pk4`) in parallel with a stable print order and fixed ZIP timestamps. It records a
`.build-stamp.json` in the output directory and skips packs whose inputs and existing archive bytes
are unchanged; pass `--force` to rebuild every pack. `tests/test_packs.py` inspects the manifests,
declarative schemas, and archive entries. `tests/test_locales.py` checks catalog keys, configuration
tokens, and glyph coverage. `tests/test_widescreen_hud.py` validates the `WidescreenHUDLayout` and
`schema = 1` theme files and deterministic PNG skins. `tests/test_texture_pack.py` checks 4x capture
preparation, the canonical `schema_version = 1` texture profile, and selectable pack building. The
workflow builds twice and compares the resulting bytes.
