# Start a local texture workspace

Run from the mods directory with Python 3.11+, Pillow and NumPy. Keep game
data private. Use a fresh project outside the repository. Choose one of the
starting points below.

## Build from a USA disc

Set `DISC` to the local CUE, `ROOT` to the workspace and `REMASTER_CLI` to a
compatible offline extractor. Set `BOF3_ENHANCED_ROOT` to an Enhanced source
checkout containing `tools/route.py` and `tests/routes`. Pass its built executable
in `BINARY`. The route captures require working headless Vulkan.

```sh
python -m studio prepare --root "$ROOT" extract -i "$DISC"
python -m studio prepare --root "$ROOT" prepare -i "$DISC"
python -m studio base "$ROOT" --disc "$DISC" --binary "$BINARY"
python -m studio revamp "$ROOT" revamp
```

If T1 and T2 are already prepared, start with the third command. The default
uses the full capture plan, with 24 story and camp runs followed by 132 field
routes. Each process uses a disposable save directory and a temporary mod
directory. Later runs use the camp card produced by this job. The first draw
owns a shared key. The scanner separates the font page into lettering packs.
Choose a shorter plan for a quick test. Run each plan in its own fresh root.

| Option on `studio base` | What it produces |
| --- | --- |
| `--routes title --no-terrain` | One 2,000-frame boot. This check can run before extraction. |
| `--routes story` | Eleven cumulative runs through the first McNeil road battle and the prepared terrain. |
| `--routes none` | Terrain only from T1 and T2. No game executable or replay files needed. |
| `--area area024 --area area075` | Only these terrain maps, plus the selected replay plan. |

Terrain uses verified T1 texture and palette uploads with T2 glTF UV bounds.
It preserves the original 16-bit palette flags for Enhanced’s key calculation,
skips zero-shade draws and keeps geometry bytes unchanged in the 4× map GLBs.
The USA reference check rebuilt 30,351 unique candidate keys from 200 maps
and 871 image layers. Gameplay must request the same draw rectangle and
palette for a candidate to appear. A route can leave other draws unseen.

The base builder uses portable bicubic for interface groups and a 70% bicubic,
30% nearest blend elsewhere. It produces the same file layout as `seed` below.
It needs no previous release, neural model or network service. Its pixels can
differ from historical model-assisted packs. Authored overrides, extra actor
and spell captures and independent 3D materials remain separate stages.

## Import an installed Faithful release

Use separate directories for the release and the new workspace.

```sh
python -m studio seed "$RELEASE" "$ROOT"
python -m studio revamp "$ROOT" revamp
```

The first command needs the release’s `sources.json`, the raw `.bin` and
`.json` pairs it names, and `editions/faithful/packs` with its PK4s,
`catalog.json` and `SHA256SUMS.txt`. A playable archive alone lacks the
original capture data. Keep referenced captures accessible until import
finishes. A portable release stores them under `work/render`.

The destination can already have prepared disc data. Choose a root without
`sources.json`, `work/render`, `originals`, `editions/faithful` or `maps`.
Allow space for independent copies of captures and packs, plus decoded PNGs
and map assets. The importer builds in a temporary directory on the destination
volume. It verifies capture IDs, archive hashes, membership, texture dimensions,
masks and every preview’s RGB and alpha before installing the folders.

- `sources.json` uses relative paths to the new copies in `work/render`.
- `originals/textures.json` and the 1× PNGs come from the captures. Each
  source keeps its own blend flags in the original binary.
- `editions/faithful/packs` retains shipped archive bytes. Its sibling folders
  contain 4× previews in `upscaled` and any packed `brightmaps` or `coverage`.
  Edit masks take effect at coverage values of 128 and above.
- When present, `map-packs.json` or `maps/index.json` supplies the map index.
  Referenced area folders are copied when available. A metadata-only release
  needs separate meshes for 3D viewing.

The second command builds a new Revamp edition from the decoded originals.
It runs the base treatment. Authored overrides, other editions, sprite sheets
and prepared disc assets are separate stages. Existing edits in the release
stay there. For details see [Studio](studio.md).

## Start from a base build instead

When building the Faithful archives from `base/packs` and `captures` under
`$BUILD`, use the portable bicubic interface scaler by default. To use
ComfyUI’s ImageScaleBy explicitly, insert its directory between `"$BUILD"`
and `"$ROOT"` in the first command. This path rebuilds interface textures.
Use `seed` above to retain an installed release exactly.

```sh
python -m studio build "$BUILD" "$ROOT"
python -m studio textures extract "$ROOT/editions/faithful/packs" "$ROOT/sources.json" "$ROOT/originals"
python -m studio preview "$ROOT"
```

## Check in Enhanced

Launch each installed edition separately with the same game and profile.
Supply `--binary` if Enhanced is outside the configured location.

```sh
python -m studio launch --root "$ROOT" --disc "$DISC" --edition faithful --profile balanced
python -m studio launch --root "$ROOT" --disc "$DISC" --edition revamp --profile balanced
```
