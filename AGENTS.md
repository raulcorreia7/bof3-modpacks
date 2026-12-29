# Agent guide

Mod pack sources and pack build tools live here. Use your own branch and worktree; never edit a
shared `main` or `enhanced` checkout as a workspace.

## Rules

- Public pack archives and `catalog.toml` are published from `bof3-mods`; this repository is the
  source and build tree. Keep pack filenames, manifests, and catalog hashes reproducible.
- Mods target Enhanced, not Classic. Base hook/script work on the `enhanced` branch patterns and
  validate packs with `python3 build.py`, `test_packs.py`, `test_locales.py`, and the relevant
  tests.
- Retail game fixes belong in `bof3-decomp` `main` via pull request first, then sync through
  `bof3-decomp` `enhanced` into the ports.
- Follow [CONTRIBUTING.md](CONTRIBUTING.md) for pack and engineering rules.
- Never commit game data, retail assets, local paths, or generated build output.

## Current architecture and breadcrumbs

- **Unified base version:** Pack manifests in `build.py`, `packs/*/mod.toml`, `texture_pack.py`,
  and `faithful.py` use `schema = 1` (`category` and `version` metadata); display profiles in
  `texture_pack.py` and `faithful.py` use `schema_version = 1`.
- **Archive format and texture sets:** Plain `.zip` archives are the primary pack format, with
  legacy `.pk4` fallback retained for existing builders (`build.py`, `catalog.py`, `opening_pack.py`)
  and published packs. `texture_pack.write_texture_set()` writes deterministic, profile-free `.zip`
  texture sets with `mod.toml` (`schema = 1`, `textures = true`, `default_enabled = true`) bounded
  to the 1,000-entry and 64 MiB texture loader limit.
- **Optional 60fps opening movie packs:** `opening_pack.py` packages user-supplied
  `opening-{720,1080,1440}.mpg` streams into a standalone `movie = true` archive (`.zip` primary,
  legacy `.pk4` fallback; 256 MiB limit) and prints its `catalog.toml` entry. See
  `docs/opening-movie.md`. Never commit video binaries.
- **Separated catalog tooling and examples:** `catalog.py` packs mods, generates unified schema `1`
  catalogs, and validates HTTPS, SFTP, `file://`, loopback HTTP, or relative sources (see
  `docs/hosting-a-catalog.md`). Minimal sample mods live in `examples/`, separate from official
  `packs/`.
- **Public cross-project links:** Pack runtime and loader live in
  [bof3-enhanced](https://github.com/raulcorreia7/bof3-enhanced), published archives and
  `catalog.toml` live in [bof3-mods](https://github.com/raulcorreia7/bof3-mods), and retail fixes
  go through [bof3-decomp](https://github.com/raulcorreia7/bof3-decomp).
- **Limitations:** Selectable texture sets are capped at 64 MiB and 1,000 entries (including
  `mod.toml`); general selectable packs are capped at 256 MiB and 1,024 entries; `themes.pk4` is
  retired from builds. Publishing rebuilt `schema = 1` packs must be coordinated with the
  matching Enhanced release.

## Craft, separation of concerns, and verification

- **Separation of concerns:** `bof3-status` owns decompilation progress only; `bof3-previews` owns
  visual previews (`Shorts`, `Matrix`, `Tracks`, `<1.5 MB` silent `+faststart` H.264 shorts,
  shareable URLs, and one-click in-game repro snippets).
- **Library-first, zero sprawl:** Reuse Python stdlib, `ruff`, `stylua`, `Makefile`, and existing
  pack builders instead of adding standalone wrapper scripts. Delete dead wrappers, duplicate tests,
  and bloat when touching an area.
- **Shift-left verification:** Turn every escaped pack, manifest, locale, or schema defect into a
  permanent regression test. Run `make format CHECK=1`, `make lint`, and `make check` (reproducible
  dual-build packs and full tests) before pushing, and report caveats honestly.
- **Prose and commit hygiene:** Omit AI co-author trailers, em/en dashes, spaced double-hyphen
  separators, and private repo or runner names.
- **Visual, asset, and UI PR evidence:** Every PR touching visuals, shaders, lighting, shadows,
  water, particles, assets, or native UI must use `## Summary` / `## Visual Proof` /
  `## Verification`, publish allowlisted visual proof to `raulcorreia7/bof3-previews` (never
  `bof3-status`) with HTTP-200 verified raw URLs in the PR body, include before/after lossless WebP
  comparisons (with 2x crops and shareable track links), cover setting/aspect/quality permutations
  (`4:3`, `16:10`, `16:9`, `21:9`/`4:1`, presets, Vanilla 0-LSB control checks), and include
  silent looping MP4/GIF shorts (`<= 1.5 MB`, `-an -movflags +faststart`) for animated, motion,
  water, battle, or UI-feel changes.
