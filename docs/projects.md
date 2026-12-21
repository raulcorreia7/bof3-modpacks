# Move an editable Studio project

Use **Source ZIP** to move work between computers, desktop Studio and the browser. The archive carries the files, revisions, names, texture keys and processing history. The recipient can open it without the original disk paths or a copy of the exporting workspace.

Use **Runtime ZIP** for Enhanced. It contains cooked PK4 packs based on the selected installed edition. Keep the source ZIP for later editing. A runtime ZIP cannot recreate the source revisions.

## Start or switch projects

Open **Projects** and choose **New project** to start with an empty file list. Enter a name and choose **Create**. Use **Rename** to change the displayed name. The **Project** picker switches between independent collections and remembers the last one opened. If two projects have the same name, the picker includes their IDs.

**Import files** adds loose files to the current project. **Import project** opens a source backup as a separate project, even when a project with that name already exists. Save or discard pending text edits before switching. Source imports and exports work in an empty workspace. Texture linking and runtime export become available with an installed texture catalog. Imported links survive a round trip through a workspace without textures.

Desktop Studio keeps the existing project under `projects/studio/index.sqlite`. Additional projects have separate indexes in `projects/studio/drafts/`. The indexes share immutable files in `projects/studio/objects/`. Use **Source ZIP** to move an individual project.

## Edit and export

1. Select the destination project, then choose **Import files**.
2. Select an item to inspect it. Edit small UTF-8 text files in the panel. For other tools choose **Save copy**, edit that file, then choose **Replace**. Restore an earlier revision to make it current while retaining the later revisions.
3. For an image, enter a renderer key or select a target in **Textures**, return to **Projects** and choose **Use selection** and **Link**. A linked PNG, JPEG, WebP or TIFF must match the target aspect ratio for export. The game retains the underlying artwork below transparent pixels. Use the source ZIP for models, video, audio, shaders, data and other references.
4. Choose **Selected** or **All active** and save a **Source ZIP**. To include archived items too, switch to **Archived** and choose **Back up all files including archived**.

## Choose which textures go into a runtime ZIP

In **Projects**, choose **Selected** or **All active**, then select an installed base edition. The number on **Runtime ZIP** counts linked items. Choose the scope before exporting.

| Scope | Contents | When to use it |
|---|---|---|
| **Full packs** (default) | Each affected PK4, including the base edition's other textures in that pack | Replace an entire pack |
| **Exact keys** | Only the linked textures and their existing coverage masks and brightmaps | Add a small override on top of existing packs |

Load exact PK4s after your base textures. A shared key changes wherever the game draws it. Resolve duplicate bindings by selecting one item, unlinking or archiving a duplicate. Exporting leaves installed packs untouched.

## Export from Compare

Use **Pin A** and **Pin B** to collect items from different tools. In **Compare**, use **+** to include specific pins. With no pins marked, export uses the active pair.

- **Original ZIP** copies each available encoded source. For a decoded 1× texture that source is a PNG. For a recording it is the recorded file. **Modern ZIP** copies the corresponding treatment or saved edit.
- **All files ZIP** collects all available original and modern files. In these file ZIPs, `manifest.json` records each pin's role, relative name, stored path, size and SHA-256 digest. Identical bytes share one path. Limit each file to 128 MiB and each ZIP to 4,096 entries. The total input limit is 256 MiB in the browser and 2 GiB on desktop.
- **Editable ZIP** preserves the selected project items and their history. Open it with **Import project**. If an item changed after pinning, refresh the project and pin it again.
- **Exact PK4** uses the pinned editions for installed artwork or the **Projects** base edition for linked revisions. The button shows the key count. In the browser, **Exact PK4 via server** sends the selected artwork to the Studio server.

## Browser

Browser projects live in IndexedDB for the current site and workspace. Existing workspaces without a workspace ID continue to use their original browser database. Opening another workspace with its own ID shows a separate project list. Export a source ZIP to transfer a project between workspaces or to desktop Studio. Back up before clearing browser data. Dropping files onto the workspace imports them as loose assets.

Import, backup and checksum verification keep asset bytes on the device. Choosing a server processing method or runtime export sends selected image data to Studio.

Use desktop Studio for ZIP64 or projects exceeding the browser's 256 MiB import limit. Desktop and browser Studio read older `.bof3.json.gz` backups. These backups lack full processing ancestry, so each stored revision becomes an independent input.

To test both checksum paths after building the web pages, run `python3 studio/tests/browser/projects_lan.py` from `mods` using the [browser test environment](../studio/tests/browser/README.md). It intercepts every page request locally and checks that changing bytes while recomputing the ZIP CRC still causes import to fail.

## Command line

Run from the `mods` directory with Studio's Python environment. Choose unused ZIP filenames. Replace `$ROOT`, `$DEST` and the example files with your paths. The CLI writes JSON to standard output. The local list includes absolute paths for previews. The source archive stores portable names.

Commands without `--project` still use the original `studio` project. The JSON response includes the selected `draft` ID and a `projects` list of ID and name pairs. Set `PROJECT` to an ID from that list. Use `--project active` to address the last project opened in Studio. The `open` command changes that selection. Supplying an explicit ID lets different windows work independently.

```sh
python3 -m studio workspace --root "$ROOT" new "Forest maps"
python3 -m studio workspace --root "$ROOT" --project active list
python3 -m studio workspace --root "$ROOT" --project "$PROJECT" rename "Winter maps"
python3 -m studio workspace --root "$ROOT" open "$PROJECT"
python3 -m studio workspace --root "$ROOT" --project "$PROJECT" import map.png
python3 -m studio workspace --root "$ROOT" --project "$PROJECT" export winter.zip --include-archived
python3 -m studio workspace --root "$DEST" import-project winter.zip --new
```

Omit `--new` to append backup items to the destination project. Matching item IDs receive fresh IDs, preserving previous revisions.

```sh
python3 -m studio workspace --root "$ROOT" import portrait.png material.glsl
python3 -m studio workspace --root "$ROOT" list
python3 -m studio workspace --root "$ROOT" export studio-source.zip --include-archived
python3 -m studio workspace --root "$DEST" import-project studio-source.zip
python3 -m studio workspace --root "$DEST" list
```

For a 40 × 48 portrait targeting the example key below, set `ID` to the item ID from the destination list. The destination needs the matching installed catalogs and packs.

```sh
python3 -m studio workspace --root "$DEST" bind "$ID" 40x48-570d1eb6246e8e6c
python3 -m studio workspace --root "$DEST" process "$ID" revamp
python3 -m studio workspace --root "$DEST" export portrait-source.zip --id "$ID"
python3 -m studio workspace --root "$DEST" export portrait-runtime.zip --runtime --edition revamp --id "$ID"
python3 -m studio workspace --root "$DEST" export portrait-only.zip --runtime --exact --edition revamp --id "$ID"
```

Repeat `--id` to select multiple items. The last example uses **Exact keys**. Omitting `--exact` keeps the full owner packs. For a version check, pass one `--expect ID:VERSION:KEY` per selected item using the values from `list`. Leave the final field empty for unbound items.

## Source ZIP v1

- `project.json` contains `version: 1`, optional project `name` and an `items` array. The manifest limit is 16 MiB. An item has a 12-digit hexadecimal ID, display filename, kind, optional archive flag, renderer key or empty string, and ordered versions.
- Each revision records its one-based `version`, `method`, `input`, `file` and `bytes`. Input points to a human-supplied original revision. A restored or processed revision keeps its input so desktop processing can restart from that source. Browser metadata can also include the revision filename, MIME type, note and Unix timestamp in milliseconds.
- `objects/<sha256>.<extension>` contains the exact bytes for each distinct object. Names and notes use UTF-8 in the manifest. The archive carries no installation directories. Asset contents are copied verbatim, so include needed companion files and check external references in your own models or scripts.
- Import checks object names, byte counts, checksums and revision links. A failed import leaves the existing catalog unchanged. A source project can retain a texture link even when that key is unavailable locally. Runtime export checks the installed edition.
