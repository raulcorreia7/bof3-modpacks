# Agent guide

Mod pack sources and pack build tools live here. Use your own branch and worktree; never edit a
shared `main` or `enhanced` checkout as a workspace.

## Rules

- Public pack archives and `catalog.toml` are published from `bof3-mods`; this repository is the
  source and build tree. Keep pack filenames, manifests, and catalog hashes reproducible.
- Mods target Enhanced, not Classic. Base hook/script work on the `enhanced` branch patterns and
  validate packs with `python3 build.py`, `test_packs.py`, `test_locales.py`, and the relevant
  tests.
- Keep pack boundaries explicit and packs composable and replaceable: one concern per pack,
  validated manifests, deterministic generated files, and plain domain-facing names without
  unnecessary `Bof3`/`BOF3_` prefixes.
- Model pack options and profiles with explicit data/schemas instead of ad-hoc flags; keep
  compatibility checks and failure messages plain.
- Retail game fixes belong in `bof3-decomp` `main` via pull request first, then sync through
  `bof3-decomp` `enhanced` into the ports.
- Never commit game data, retail assets, local paths, or generated build output.
