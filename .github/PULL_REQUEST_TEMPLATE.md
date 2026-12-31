<!-- Title: a conventional subject, such as `fix: ...` or `docs: ...`. -->

## Links

<!-- Pack GitHub Discussion, preview workbench URL, and related public issues or pull requests. -->

## What

<!-- One or two sentences in the present tense: what changes. -->

## Why

<!-- One sentence: why the change is needed. -->

## How to reproduce

<!-- Pack build commands, install steps, TOML/CLI examples, and the preview URL or Run in Game settings that reproduce the change. Write N/A if internal-only. -->

## How to contribute

<!-- Where others edit, test, or report on this work: docs, files, checks, follow-up scope, and discussion link. -->

## Visual proof

<!-- Before/after screenshots, clips, or workbench links for texture, lighting, atmosphere, or Studio UI changes. Write N/A otherwise. -->

## Verification and numbers

<!-- Exact commands run and empirical metrics (pack counts, SHA-256 checks, byte deltas, test counts). -->

## Checks

- [ ] `make lint` and `make check` pass.
- [ ] `kacl-cli verify` passes when `CHANGELOG.md` changes.
- [ ] No private paths, game data, or video binaries are committed.
- [ ] `CHANGELOG.md` and docs are updated when pack behavior or schemas change.
