# bof3-modpacks agent guide

Pack sources (`packs/`, `examples/`), 13 localization catalogs (`locales/`), pack builders
(`build.py`, `pack_writer.py`, `catalog.py`, `texture_pack.py`, `faithful.py`, `opening_pack.py`),
and helpers under `tools/`. Archives and `catalog.toml` publish from `bof3-mods`; the runtime lives
in `bof3-enhanced`; retail fixes land in `bof3-decomp` `main` first.

## Scope and boundaries

- Manifests, catalogs, and mappings use `schema = 1`. Packs are deterministic `.zip` archives
  (`<= 256 MiB`, `<= 1024` entries) with legacy `.pk4` read compatibility only; `themes` is retired.
- Strict clean-room privacy: never commit retail game data, disc images, extracted assets, opening
  videos, local paths, private repository or runner names, or generated build output.

## Previews

- Visual before/after previews belong in `bof3-previews` as JSON data and WebP/MP4 media under
  `public/previews/`, never in `bof3-status`.
- Inspect PR preview bundles headless and muted with `make preview-pr PR=<num>` (in
  `bof3-previews`).
- PRs touching visual packs, UI, fonts, lighting, or brightmaps include a `## Visual Proof` section
  linking `bof3-previews` or a `no-visual-change: <reason>` line.

## Rules and checks

- Write plain, concise text in docs, comments, and PRs. Skip filler and unnecessary jargon; use
  exact domain terms when they add precision.
- Fix root causes with zero shims or waivers. Keep functions small (`ruff` C901 max complexity 15),
  use frozen dataclasses for option bundles, and keep `make check` on Python 3.11+ stdlib only.
- Work in an isolated branch and worktree outside `/tmp` (`git config --local core.fsmonitor false`);
  remove it after merge.
- Run `dprint check`, `make format-check`, `make lint`, `make check` (reproducible dual builds plus
  pack, locale, and unit tests), and `ripwire --quality-delta`.
- Use zero AI co-author trailers, zero em or en dashes, and zero spaced double-hyphens. Never amend
  or force-push shared history.
