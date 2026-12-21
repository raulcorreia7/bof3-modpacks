# Sprite preview storage

Run from `mods` with the Studio Python environment. The inputs are the native
sprite sheets in `work/t2-prepared`, the prepared index and the matching
`frames/` animation metadata. Treat `sprite-editions/` as a generated cache.
Copy a frame to an editing project before changing it. In-place writes to a
hardlinked PNG affect every path sharing its inode.

## Verify and compact a complete edition

```sh
root="$HOME/bof3-studio"
python -m studio sprites "$root" faithful --audit
```

The audit is read-only. It rebuilds the crop manifest from source, compares
all registered paths to the published edition, checks PNG structure, RGBA
mode and dimensions, and compares file bytes within each crop. It also checks
owners, permissions and filesystem identity. Different outputs for a shared
crop are preserved. Previously linked files count once toward allocated
storage. Estimated savings use allocated filesystem blocks where available.

Use the next command only on completed generated editions while other writers
are stopped. It changes file links on disk. A second audit should report zero
eligible duplicates. Omit the edition arguments to process all configured
editions, or supply several names to limit the scope.

```sh
python -m studio sprites "$root" faithful --deduplicate
python -m studio sprites "$root" faithful --audit
```

Each edition is checked before any of its links change. The tool rejects
symlinked output folders and frames, and existing links outside a crop.
Each replacement is atomic. If interrupted, rerun the audit before continuing.
The tool never edits the native sheets, the `frames/` bicubic baseline,
imports, user edits, active game packs, or other editions. File paths and
animation metadata stay unchanged. These checks cover known generated paths,
not the provenance of arbitrary files placed manually in the preview cache.

On the 19-edition gallery before the revision 2 rebuild, a read-only audit
found 624,431 duplicate PNGs among 856,444 paths. Eligible space was
41,009,221,632 of 61,636,591,616 allocated bytes (66.5%). The audit preserved
365 distinct variants of repeated source crops. Actual savings depend on
the edition mix, renderer revisions and filesystem.

## Render a new edition

Choose a fresh workspace with matching prepared inputs and frame metadata.

```sh
python -m studio sprites "$workspace" revamp rework --workers 6
python -m studio sprites "$workspace" revamp rework --audit
```

The renderer scales and encodes each distinct source crop once. It creates
hardlinks for aliases in the same edition and falls back to independent copies
if linking is unsupported. Moving an edition with a tool that expands links
can increase disk usage. Copy both `manifest.json` and `render.json` with
the preview folders.

The source manifest retains paths and native crop digests. The render sidecar
tracks a shared pipeline revision and a per-edition recipe revision. Increment
the edition's `revision` in `studio/editions.json` when its treatment or model
changes. Increment the pipeline revision in `studio/actors/sprites.py` for changes to
shared preparation or compositing. A missing sidecar means pipeline 1,
revision 1. Legacy previews remain viewable and auditable. Rendering or
resuming with a different recipe requires a fresh destination. Sheet imports
reject mismatched recipe versions.

## Verify installed game previews

The animation sheets above and the game’s individual render keys have separate
checks. To compare the installed game previews against the PK4 archives, run

```sh
python -m studio verify "$HOME/bof3-studio" --complete --pixels --jobs 4
```

This command is read-only. `--complete` requires all supported editions,
matching display profiles and no extra original or upscaled PNGs. The default
verification checks archive hashes, membership, geometry, PNG structure and
sprite playback metadata. Every installed coverage mask and brightmap must be
byte-identical to its archived sidecar. Missing, mismatched and orphaned
sidecars fail verification even without `--pixels`.

`--pixels` adds Pillow decoding. The verifier compares every RGB channel,
including color beneath transparent pixels. A preview can use different PNG
compression from its packed render. Expected alpha comes from the nearest
4× expansion of the original transparency or the 4× coverage mask, where
values of 128 and above are visible. Every render key gets its own check,
including hardlinked aliases. The packed render supplies RGB. Its alpha
cannot override the game's coverage rules.

`--jobs` controls concurrent archive checks. It defaults to one. Four workers
are a reasonable choice for a local SSD. Lower the count when memory or
storage bandwidth is limited. Omit `--pixels` for standard-library verification.
