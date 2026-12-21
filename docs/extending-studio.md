# Extend Studio

The [Rune crate](../studio/native) owns both editor targets. The
[Python package](../studio) handles local tools, stage orchestration and
publication. Use a fresh project for a new recipe and a small partial
project to check setup, navigation and missing inputs.

## Add a tool or a route

1. Add a row in [navigation.json](../studio/navigation.json). Give the Rust
   variant, route ID and shortcut unique values. Keep K for command search.
   Use an alias to preserve old bookmarks. [build.rs](../studio/native/build.rs)
   generates the tab enum and tool list.
2. Connect tool state, activation, polling, pending edits and rendering in
   [lib.rs](../studio/native/src/lib.rs). Stop media when leaving a page. Use
   the existing [controls](../studio/native/src/ui/controls.rs) and
   [listening level](../studio/native/src/media/volume.rs).
3. Identify the minimum published input in [home.rs](../studio/native/src/home.rs).
   A missing input can then lead to project setup. Test the tool with an empty
   project and with optional data absent. Set its minimum layout width in
   [chrome.rs](../studio/native/src/navigation/chrome.rs).
4. Resolve asset links in [selection.rs](../studio/native/src/navigation/selection.rs).
   Share the same route between Library actions, keyboard search and browser
   history. For example, `data?table=enemies&area=024` chooses an area, while
   adding an `id` selects an exact row. Keep the requested selection until the
   corresponding index has loaded.
5. Publish searchable records in [navigation.py](../studio/project/navigation.py).
   Keep large lists on demand. A prepared-file link uses the inventory path
   index and a texture key uses the separate key index.

## Read and save a project

Use [storage](../studio/native/src/storage.rs) for file presence, reads and
images. [Load](../studio/native/src/storage/load.rs) wraps background tasks
on desktop and browser jobs on WebAssembly. Replacing a pending load drops
its receiver so a previous selection cannot overwrite the current one.

[Projects](projects.md) stores desktop drafts through the `workspace` command.
The browser uses project-scoped IndexedDB. A format change may involve the
[Rust format](../studio/native/src/projects/format.rs), [browser adapter](../studio/native/src/projects/browser),
[store](../studio/project/store.py) and [portable archive](../studio/project/portable.py).
Test transfer in both directions. Keep paths relative and verify hashes after moving the project.

[app_catalog.py](../studio/app_catalog.py) publishes the browser manifest
and compact indexes. Add optional fixed files to `FIXED`, or extend `_presence`
for sparse sets. Check the served paths in [serve.py](../studio/serve.py)
and the [browser mapping](../studio/native/src/web.rs). Keep local paths,
drafts, saves and settings out of responses. Use the existing request size
limits and validated builders for new imports or exports. Run
`python3 -m studio app --root "$ROOT" --catalog-only` after catalog changes
when the watcher is off.

## Add a stage or another treatment

1. Register the command in [__main__.py](../studio/__main__.py) and a new
   stage in [stages.json](../studio/stages.json). The desktop picker and
   Python planner share this list.
2. Add the stage plan and readiness counts in [pipeline.py](../studio/pipeline.py).
   Put input and model checks in [pipeline_inputs.py](../studio/pipeline_inputs.py).
   `--dry-run` should report missing inputs before creating a build directory.
3. For a generator that owns an output directory, record its output argument
   position in `GENERATED`. The pipeline builds the new files separately,
   checks fingerprints in `.studio-generated.json` and rolls back a failed
   publication. Keep the previous files when an artist has edited them.
4. For a new treatment, check [editions.json](../studio/editions.json),
   [styles.py](../studio/styles.py) and the [processing package](../studio/processing).
   Preserve render keys, coverage and timings. Update references and tests
   that require a complete set. For optional model detail, follow the
   `--faithful-model` checks and the [desktop stage controls](../studio/native/src/home/stages.rs).
   Test both the default and opt-in plans.

## Check the changes

Run the [stage and navigation tests](../studio/tests), then run these commands
from the repository root. The [browser checks](../studio/tests/browser/README.md)
exercise real routing, playback and imports. Use [the complete pipeline](pipeline.md)
for changes to archive membership or pixel output.

```sh
python3 -m unittest studio.tests.test_stages studio.tests.test_navigation
python3 -m unittest studio.tests.test_app_catalog studio.tests.test_serve
cd studio/native
cargo fmt --all -- --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked --lib --target wasm32-unknown-unknown -- -D warnings
```
