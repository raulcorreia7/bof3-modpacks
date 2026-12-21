# Contributing to Mod Packs

This repository holds the pack sources, build scripts, and Studio/remaster tooling; public pack
archives and `catalog.toml` are released from `bof3-mods`.

## Workspace and branches

- Work in your own topic branch and Git worktree, not in a shared checkout of `main` or
  `enhanced`:

  ```sh
  git worktree add ../bof3-modpacks-<topic> -b <topic>
  ```

- Base mod and hook work on Enhanced (`enhanced` branch patterns / Enhanced worktree), not
  Classic. Keep pack scripts and generated files deterministic and reproducible.
- Run the relevant checks before reporting done: `python3 build.py dist`, `test_packs.py`,
  `test_locales.py`, `test_remaster.py`, `test_texture_pack.py`, and the other affected test file.
- Retail game fixes belong in `bof3-decomp` `main` via pull request first, then sync through
  `bof3-decomp` `enhanced` into the ports.

## Release cadence

Pack releases are published from `bof3-mods`. Accumulate user-visible pack changes and cut
substantial releases when a meaningful batch is ready; avoid one-change minor or patch releases
unless urgent (security, data loss, or a critical regression). Keep versions, pack catalogs, and
changelogs coherent between `bof3-modpacks` and `bof3-mods`.

## Engineering rules

- Keep pack and tool boundaries explicit; one pack owns one concern and validates its manifest.
- Prefer small, composable, replaceable packs and data-driven schemas over special cases.
- Model profiles, settings, and lifecycle with explicit data/state tables, not ad-hoc flags.
- Keep modules small and cohesive; remove dead files and boilerplate instead of adding layers.
- Use simple domain-facing names without unnecessary `Bof3`/`BOF3_` prefixes, and test pack
  outputs, round trips, and repack determinism with small deterministic tests.
- Never commit game data, retail assets, local paths, or generated build output.
