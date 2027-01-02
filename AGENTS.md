# Agent guide

## Repo scope, ownership, and entry points

- `bof3-modpacks` owns pack sources (`packs/`, `examples/`), localization catalogs
  (`locales/`), pack build tools (`build.py`, `pack_writer.py`, `catalog.py`,
  `texture_pack.py`, `faithful.py`, `opening_pack.py`), artist tools under `tools/`, and
  the `studio/` tooling tree (`studio/*.py`, `studio/tests/`, `studio/native/`).
- Pack archives and `catalog.toml` publish from
  [bof3-mods](https://github.com/raulcorreia7/bof3-mods); the runtime lives in
  [bof3-enhanced](https://github.com/raulcorreia7/bof3-enhanced); retail fixes go to
  [bof3-decomp](https://github.com/raulcorreia7/bof3-decomp) first.
- Read [README.md](README.md), [CONTRIBUTING.md](CONTRIBUTING.md), and
  [docs/building.md](docs/building.md) before changing a pack or tool.
- Entry points: `make build`, `make brightmaps`/`make opening-60fps` (with `INPUT`),
  `make test`, `make lint`, and `make check`; run `make doctor`/`make setup` first.
- Manifests, catalogs, and mappings use `schema = 1`; selectable packs are deterministic
  ZIP archives (`<= 256 MiB`, `<= 1024 entries`); `themes` is retired. `tools/` holds
  `check_luau.py`, `locale_font.py`, `generate_brightmaps.py`,
  `generate_widescreen_hud.py`, `modernize_assets.py`, and `verify_models.py`.

## Engineering and craft rules

- Fix root causes instead of adding workarounds, shims, or compatibility layers; leave
  zero debt, slop, or duplication in touched areas.
- Design shallow interfaces over deep implementations. Keep functions cohesive and
  small, target CCN `<= 15`, and never exceed 25.
- **Physics-limit engineering on hot paths:** compute hardware floors (memory bandwidth,
  cycles per frame, core scaling, p99 latency) before optimizing; reject caches, timeouts,
  limits, and caps as crutches until the underlying code is fast; keep only paired measured
  wins.
- Ablate aggressively: enforce `ripwire --quality-delta` 0 gating and `ripwire --dead-code` 0
  without waivers, `ast-grep` structural invariants, and continuous deletion of dead code,
  redundant scripts or wrappers, duplicate rules, and low-value or tautological tests. Keep
  tests lean, deterministic, behavioral, and tied to real gates.
- Prefer the standard library, existing repo libraries, and native tools (`rg`, `fd`,
  `ast-grep`, `ruff`, `stylua`, `selene`, `luau-analyze`) over custom wrappers.
  `make check` needs no third-party Python package.
- Prefer explicit CLI flags and Make variables over new environment variables when
  adding configuration.
- Keep prose present tense with sentence-case headings, one fact per home, and no
  changelog or last-updated sections.
- Follow Factorio's two-stage data/control split with strict typed Luau and deterministic
  ZIP packs. Keep manifests, catalog hashes, and dual-build outputs reproducible, keep
  retired packs rejected, and never commit generated build output.
- Keep crystal materials subtly reactive with strictly hue-locked emissive glow (`<= 2 deg`
  drift) and dielectric Fresnel sheen without changing authored colors, never flat,
  dead, or washed toward green or white.
- Keep HUD and UI packs entirely 1:1 to retail BOF3 behavior, look, sound, and feel,
  including navigation, cursor cadence, authentic SPU SFX, real disc textures, and
  CLUTs. Layer modern, accessible, moddable, resolution-independent capabilities for 4:3
  to 32:9 and 1280x800 cleanly on top.

## Previewing changes and PR previews

- Pack texture, model, UI, or other visual changes use the shared
  [bof3-previews](https://github.com/raulcorreia7/bof3-previews) workbench, never
  `bof3-status`.
- Add media under `public/previews/` and declare tracks in `public/previews/site.json`
  and `public/previews/catalog.json` (`schema: 1`, `share.summary`, `share.og`, and
  declarative `repro` steps). Preview changes are pure data with zero code edits to the
  workbench.
- In `bof3-previews`, run `make preview` and `make preview-pr PR=<N>`; link the live
  track and reproduction steps in the pull request.
- Preview MP4s are 6-12 second full-arc clips at `>= 1280x720`: Before lead-in, During
  effect and impact, then After with reaction and settle, `<= 8 MB`, `+faststart`
  H.264/AAC with real `--audio-out` audio.
- Keep retail game data, private asset packs, local paths, and private repository or
  runner names out of previews, docs, and commits.

## Worktrees, gates, privacy, and commits

- Work in a topic branch and worktree outside `/tmp` (`git worktree add
  ../bof3-modpacks-<topic> -b <topic>`), set `core.fsmonitor=false`, and never edit
  shared `main` or `enhanced` checkouts as a workspace.
- Shift left with the narrowest local gates: `make format-check`, `make lint`, and
  `make check` (reproducible dual builds plus pack, locale, and unit tests). Keep
  `.github/workflows/packs.yml` aligned with these commands and run `make check` before
  merge.
- Group related edits into one consolidated pull request. Use independent visual and adversarial QA.
- Public privacy boundary: never commit or name retail game data, disc images, local
  filesystem paths, home directories, or private repositories and runner names.
- Author commits naturally as the repository owner. Use no AI co-author trailers, no em
  or en dashes, and no spaced double-hyphen separators. Never amend, force-push, or
  rewrite history.
