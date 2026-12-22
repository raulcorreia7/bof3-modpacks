# Build and verify the packs

Use Python 3.11 or newer. Run these commands from this repository's root.

```sh
python3 build.py dist
python3 test_packs.py dist
python3 test_locales.py
python3 test_remaster.py
python3 test_texture_pack.py
python3 -m unittest test_faithful
```

`build.py` writes `languages.pk4`, the three script packs, and the two data packs
in parallel with a
stable print order and fixed ZIP timestamps. It records a `.build-stamp.json`
in the output directory and skips packs whose inputs and existing archive bytes
are unchanged; pass `--force` to rebuild every pack. `test_packs.py` inspects
the manifests and archive entries.
`test_locales.py` checks catalog keys, configuration tokens and glyph coverage.
`test_texture_pack.py` checks 4× capture preparation, the canonical `schema_version = 1` texture
profile and selectable pack building. The workflow builds twice and compares the resulting bytes.

Use `python3 build.py dist --remaster` to also create the standalone `remaster.zip`. The archive
contains the generic profile and offline generator. Run `test_remaster.py` with `BOF3_TREE` set to
a private extracted US disc folder to include the retail generation check.
