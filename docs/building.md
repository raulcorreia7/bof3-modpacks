# Build and verify the packs

## Requirements

Use Python 3.11 or newer and Luau 0.750. Put `luau` and `luau-analyze` on `PATH`, or pass the path
to `luau` with `luau-analyze` beside it.

## Build and test

Run these commands from this repository's root.

```sh
python3 build.py luau dist/rc3
python3 test_packs.py luau dist/rc3
python3 test_locales.py
python3 -m unittest -v test_catalog
```

`build.py` runs the profile and theme generators, compares their output with the checked-in TOML,
and writes the 20 archives (19 packs plus `languages.pk4`) in a stable order with fixed ZIP
timestamps. `test_packs.py` type-checks
pack scripts, tests and legacy victory callbacks with strict Luau. It also checks the runtime hooks
against a frozen v1 context, exercises behavior and inspects the archive entries. The workflow
builds twice and compares the resulting bytes.

## Publish the Mod Store catalog

To prepare the public Mod Store catalog, supply the final archive directory and the actual release
tag.

```sh
python3 catalog.py dist/rc3 v0.1.0-rc.3 > catalog.toml
```

The generator reads each pack's manifest and writes its release URL, SHA-256 digest and byte count.
Compare the catalog against the exact published assets. The public releases carry the finished PK4s,
and the public Mod Store reads the
[official catalog](https://github.com/raulcorreia7/bof3-mods/blob/main/catalog.toml). Build scripts,
pack sources and engine integration tests stay in their development repositories.

## Check a gameplay replay

`check_route.py` checks an Enhanced observation directory from the private integration suite's Dauna
exterior route. Run it with `nightfall`, `teepo` or `multi` and the path to the observations. The
report and log let the check verify scene order and plugin effects. Use seed 42 for this route.
