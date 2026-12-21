# Edit area dialogue

Studio uses the prepared USA message banks and the `bof3` command-line tools.
It builds a private, independently playable copy of the extracted game.
Enhanced loads that copy through `--disc`. Its overlay language catalogs and
private asset packs do not support area dialogue.

Keep both the generated index and game folder private. They contain material
from your disc. Keep a separate edit project with only your changes.

## Inspect the original messages

Run from the mods workspace. Each output must be new and outside the source
disc directory.

```sh
root="$HOME/bof3-studio"
work="$HOME/dialogue-review"
python3 -m studio dialogue index "$root" "$work/index.json"
```

Studio reads `work/t2-prepared/messages/worldNN_areaNNN.json` in the project
and locates each matching EMI archive in `work/t1-extracted/disc`. Use
`--tree DIR` or `BOF3_TREE` to choose another complete extraction. For the
codec, Studio checks `--tool FILE`, `BOF3_TOOL`, `build/tools/bof3`, then
`bof3` on your PATH.

The index command re-encodes each prepared bank and compares its bytes with
the original message payload. It also checks the prepared metadata against
a fresh export. The US extraction has 200 area banks. To update Studio, use
`python3 -m studio dialogue refresh "$root"`. This publishes
`dialogue/index.json` and its `index.sha256` for the shared editor. The
optional `index --web` flag produces a script only for older offline readers.

Each bank gives the area number, prepared filename, EMI entry, encoded byte
count and byte limit. Each message gives its original text, encoded length,
editability, first slot and all slots pointing to that text. A shared message
changes everywhere those slots are used within that bank.

## Edit in the desktop app

Choose **Dialogue** or press **Ctrl+L** (**⌘L** on macOS). The desktop reads
`dialogue/index.json` in the Studio project. If that file is missing, generate
it once from the mods checkout and choose **Reload index**.

```sh
python3 -m studio dialogue index "$root" "$root/dialogue/index.json" --web
python3 -m studio desktop --root "$root" --tab dialogue
```

1. Choose an area or search all areas by words, commands or `#slot`. Use the
   filter to inspect shared slots, read-only entries or changed messages.
2. Edit one text field at a time between the locked commands. Shared slots
   update together. Compare the preview against the original and watch the
   bank's remaining bytes. **Restore** resets one message. **Undo** and
   **Redo** cover the last 100 edits across messages.
3. **Save JSON** writes only changes, using a fresh filename. **Open JSON**
   loads the same version 1 project as the web editor. Save or undo pending
   edits first. Invalid characters and over-budget banks block export.
4. **Check** runs the Python codec and archive checks on the current edits.
   **Build disc** repeats the checks and creates a new `dialogue-disc` inside
   the private folder you choose. Use a different parent for each build.
   Both operations require the Studio tools, prepared messages, an original
   extraction and the `bof3` executable described above. Neither operation
   saves your edit project.
5. **Use in Play** selects the newly built folder. It leaves the game stopped
   and keeps your current mode. All modes read the selected disc, including
   **Original**. In [Play](play.md), use **Game files → Reset** to restore
   automatic disc discovery. Later edits need another build and selection.

## Write an edit project

Save a UTF-8 file named `changes.json` in the review folder. This example
uses new text with the original control sequence for area 24, slot 3.

```json
{
  "version": 1,
  "changes": [
    {
      "area": 24,
      "slot": 3,
      "text": "{BOX:06}Demo{NEWLINE}{BACKSPACE}Keep this line{NEWLINE}nice and short!{BOXEND:20}"
    }
  ]
}
```

Use the integer `area` and `slot` from the index. Enter each message once
using the first shared slot. Keep every brace marker in its original order,
including operands, spelling and case. Retain the final terminator. Use the
existing `{NEWLINE}` and `{PAGE}` markers for layout. Literal line breaks,
empty messages and changes to controls are rejected. Rows with unknown
`{RAW:…}` bytes, no visible text or no recognized final terminator stay
read-only.

The US font supports ASCII letters and digits, spaces, `(),-.?!+'`, and
the fullwidth comma and colon `，：`. Each printable character costs one
byte. A bank may grow up to its original allocation rounded to 2,048-byte
sectors, with a maximum of 40,960 bytes. A successful encoding check cannot
guarantee that text fits the window. Use the dialogue preview for a first
check and play the scene in Enhanced to verify the layout. Shorter or longer dialogue
can change reveal timing and affect a recorded input route.

## Validate and play

```sh
python3 -m studio dialogue check "$root" "$work/changes.json"
python3 -m studio dialogue build "$root" "$work/changes.json" "$work/game"
python3 -m studio launch --root "$root" --disc "$work/game" --edition revamp
```

`check` rebuilds only the affected banks and archives in a temporary directory.
It verifies the decoded text, slot map and stored payload, then prints a
summary without the message text. `build` also copies the boot files, `BIN`
and `LOGO` into a fresh folder, installs the revised archives there and writes
`studio-dialogue.json` with the same summary. Source files stay untouched.
The output contains no links back to the original extraction.

For a new revision, edit the changes file and build into another fresh
folder. Select the original disc or extraction again to play without edits.
