# Agent guide

Mod pack sources, localization catalogs (`locales/`), and pack build tools live here. Work in a
topic branch and worktree outside `/tmp` (never edit a shared `main` or `enhanced` checkout, never
put worktrees or build directories under `/tmp`, and set `core.fsmonitor=false` per worktree).

## Rules

- Public pack archives and `catalog.toml` publish from
  [bof3-mods](https://github.com/raulcorreia7/bof3-mods); this repository is the source and build
  tree. Keep pack filenames, manifests, and catalog hashes reproducible.
- Mods target [bof3-enhanced](https://github.com/raulcorreia7/bof3-enhanced), not Classic. Validate
  changes with `make format CHECK=1`, `make lint`, and `make check` (reproducible dual-build packs,
  `test_packs.py`, `test_locales.py`, and unit tests).
- Retail game fixes go to [bof3-decomp](https://github.com/raulcorreia7/bof3-decomp) `main` by pull
  request first, then sync through `enhanced` into the ports.
- Keep this public repository free of game data, retail assets, local paths, generated build output,
  and private repository references. Follow [CONTRIBUTING.md](CONTRIBUTING.md).

## Previewing changes and PR previews

Pack texture, model, UI, or other visual changes use the shared
[bof3-previews](https://github.com/raulcorreia7/bof3-previews) workbench. Add media under
`public/previews/` and describe the track in `public/previews/site.json` and
`public/previews/catalog.json` (`schema: 1`, `share.summary`, `share.og`, and declarative `repro`
steps). PR previews are pure data with zero code edits to the workbench. Link the live preview
track and reproduction steps in the pull request, and never commit retail game data, private asset
packs, local paths, or private repository or runner names.

## Architecture and limits

- **Manifests and formats:** Pack manifests (`build.py`, `packs/*/mod.toml`, `texture_pack.py`,
  `faithful.py`) use `schema = 1` (`category` and `version`), and display profiles use
  `schema_version = 1`. Plain `.zip` is the primary pack format, with legacy `.pk4` fallback
  retained for existing builders and published packs.
- **Textures, locales, and movies:** `texture_pack.write_texture_set()` emits deterministic `.zip`
  texture sets (`textures = true`, `default_enabled = true`) capped at 64 MiB and 1,000 entries
  including `mod.toml`. General selectable packs are capped at 256 MiB and 1,024 entries;
  `themes.pk4` is retired. Localization catalogs live under `locales/`. `opening_pack.py` packages
  user-supplied `opening-{720,1080,1440}.mpg` streams into a `movie = true` archive (256 MiB limit;
  never commit video binaries; see `docs/opening-movie.md`).
- **Catalog tooling and examples:** `catalog.py` packs mods, emits unified `schema = 1` catalogs,
  and validates HTTPS, SFTP, `file://`, loopback HTTP, or relative sources (see
  `docs/hosting-a-catalog.md`). Minimal sample mods live in `examples/`, separate from `packs/`.
  Coordinate rebuilt `schema = 1` pack releases with the matching Enhanced release.

## Craft and verification

- **Zero sprawl (Boy Scout rule):** Reuse Python stdlib, `ruff`, `stylua`, `Makefile`, and existing
  pack builders instead of adding wrapper scripts. Delete dead wrappers, duplicate tests, and bloat
  when touching an area.
- **Shift-left verification:** Turn every escaped pack, manifest, locale, or schema bug into a
  permanent regression test. Keep commits and prose free of AI co-author trailers, em dashes, en
  dashes, and spaced double hyphens; use sentence-case headings and present tense.
- **Visual proof:** Visual PRs must use `## Summary`, `## Visual Proof`, and `## Verification`,
  publish allowlisted proof to [bof3-previews](https://github.com/raulcorreia7/bof3-previews) (never
  `bof3-status`, which owns decompilation metrics only) with HTTP-200 verified raw URLs, lossless
  WebP stills and 2x crops, aspect/preset coverage (`4:3`, `16:10`, `16:9`, `21:9`/`4:1`, Vanilla
  0-LSB control), and compact `>= 1280x720` `+faststart` H.264/AAC MP4 clips (`<= 3.5 MB`) with
  original engine `--audio-out` audio only (never synthetic audio; `-an` only if genuinely silent)
  and zero redundant GIFs.
