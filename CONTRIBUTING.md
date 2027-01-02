# Contributing to Mod Packs

This repository holds the pack sources, build scripts, and verification tools. Public pack
archives and `catalog.toml` are released from `bof3-mods`.

## Workspace and branches

- Work in your own topic branch and Git worktree, not in a shared checkout of `main` or
  `enhanced`:

  ```sh
  git worktree add ../bof3-modpacks-<topic> -b <topic>
  ```

- Base mod and hook work on Enhanced (`enhanced` branch patterns / Enhanced worktree), not
  Classic. Keep pack scripts and generated files deterministic and reproducible.
- Run the relevant checks before reporting done: `python3 build.py dist`,
  `python3 tests/test_packs.py dist`, and `python3 -m unittest discover -s tests`.
- Retail game fixes belong in `bof3-decomp` `main` via pull request first, then sync through
  `bof3-decomp` `enhanced` into the ports.

## Discussions, previews, and PR evidence

- Each official pack in `bof3-mods` has a GitHub Discussion; [docs/mods.md](docs/mods.md) lists
  every pack with its archive, preview, discussion, reproduction steps, and contribution path.
- Pack changes follow [docs/mods.md](docs/mods.md) and the pack README under `packs/<id>/`,
  `locales/README.md`, or `docs/opening-movie.md`. Visual changes also need before/after previews
  in [bof3-previews](https://github.com/raulcorreia7/bof3-previews).
- Every pull request that changes a pack or the catalog includes **Links** (the pack discussion,
  preview URL, and related public issues or PRs), **How to reproduce** (build, install, and verify
  commands; preview URL and Run in Game settings for visuals), and **How to contribute** (files,
  tests, docs, and follow-up scope). The pull request template mirrors these sections.
- Run `make format-check`, `make lint`, and `make check` before opening a pull request; add
  catalog or release changes in `bof3-mods` and verify them with `make doctor` and `make check`.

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
