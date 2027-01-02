# Contributing to Mod Packs

This repository holds pack sources, build scripts, and verification tools. Official archives and
`catalog.toml` publish from `bof3-mods`.

## Workspace and branches

- Work in an isolated topic branch and Git worktree:

  ```sh
  git worktree add ../bof3-modpacks-<topic> -b <topic>
  ```

- Target Enhanced, not Classic. Keep generated archives reproducible byte for byte.
- Retail fixes land in `bof3-decomp` `main` first, then sync into ports.
- Run `dprint check`, `make format-check`, `make lint`, and `make check` before opening a PR.

## Pull requests and releases

- [docs/mods.md](docs/mods.md) lists each official pack's archive, preview, discussion, and docs.
- Visual changes need before and after previews in
  [bof3-previews](https://github.com/raulcorreia7/bof3-previews).
- Group user-visible pack changes into meaningful releases in `bof3-mods` rather than one-change
  patches, unless an urgent fix is required.

## Engineering rules

- One pack owns one concern and validates its `schema = 1` manifest.
- Keep modules small (`ruff` C901 max complexity 15), prefer dataclasses over long argument lists,
  and remove dead code instead of adding compatibility layers.
- Never commit game data, retail assets, local paths, or generated build output.
