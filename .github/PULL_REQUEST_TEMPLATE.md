<!-- Title: a conventional subject, such as `fix: ...` or `docs: ...`. -->

## What

<!-- One or two sentences in the present tense: what changes. -->

## Why

<!-- One sentence: why the change is needed. -->

## Usage and examples

<!-- Concrete pack build commands, TOML schema snippets, or CLI examples. Write N/A if internal-only. -->

## Visual proof

<!-- Before/after screenshots, GIFs, or short clips for texture, lighting, atmosphere, or Studio UI changes. Write N/A otherwise. -->

## Verification and numbers

<!-- Exact commands run and empirical metrics (pack counts, SHA-256 checks, byte deltas, test counts). -->

## Checks

- [ ] `make lint` and `make check` pass.
- [ ] `kacl-cli verify` passes when `CHANGELOG.md` changes.
- [ ] No private paths, game data, or video binaries are committed.
- [ ] `CHANGELOG.md` and docs are updated when pack behavior or schemas change.
