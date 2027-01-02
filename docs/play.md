# Play Enhanced with local Studio packs

Studio loads a selection for one Enhanced process. It leaves the source disc and
installed packs untouched. Pack and display choices go on the command line.
Studio does not rewrite the game's settings or its saved mod selection.

## Install Studio in a Linux project

Run these commands from the mods workspace with an existing project. The first
command installs the current release and exits. Add `--build` to compile the
locked release first, or use `--binary FILE` to supply a built Studio editor.

```sh
python3 -m studio desktop --install --root "$HOME/bof3-tools"
"$HOME/bof3-tools/desktop/run-studio"
```

Launch `desktop/run-studio` from any directory or open `desktop/Studio.desktop`
in a file manager that supports local launchers. Keep the shortcut beside the
launcher. It uses the system graphics icon. The included `studio.svg` is available
for custom shortcuts. Repeating the install refreshes the editor in this
project only. It leaves the system application menu unchanged.

The launcher needs Python 3 and always opens the project containing it. Native
browsing uses the project's local indexes, originals and previews. Processing,
pack export and Play need the mods checkout and its Python dependencies. Play
also requires Enhanced and a game source. The private `desktop/.tools` file
records a relative path back to the checkout. After moving either folder, rerun
the install or set `BOF3_STUDIO_MODS` to the checkout's absolute path. Set
`BOF3_STUDIO_PYTHON` to select the interpreter for processing jobs. Keep the
desktop folder local when sharing assets.

## Play directly

Open **Play.desktop** in the project's `desktop` folder, or run the first
command below. The shortcut launches Enhanced with Revamp artwork, Rework
portraits when installed and the Balanced lighting profile. Gameplay scripts,
item replacements, audio packs and movies are opt-in. Opening Enhanced itself
uses its own saved mod selection and skips this Studio mix.

```sh
"$HOME/bof3-tools/desktop/run-play"
"$HOME/bof3-tools/desktop/run-play" --profile radiant
"$HOME/bof3-tools/desktop/run-play" --edition bicubic
"$HOME/bof3-tools/desktop/run-play" --control original
```

All Studio launch options work here. An explicit edition, pack directory,
group, mix or texture selection clears the automatic portrait choice. **4×**
disables radiance, **Balanced** uses low quality and **Radiant** uses high
quality. All three profiles render at four times the original resolution.
Use **Play → Game files → Reset** in Studio to clear manual engine and disc
choices and use the same path settings as the shortcut. If a file manager
doesn't start the game, run `run-play` in a terminal to see the launch error.

## Choose a baseline

In **Play**, use **Original** for the unmodified renderer and source audio. The
renderer comparisons bypass artwork, scripts, media, item packs and edits. The
launcher isolates windowed comparisons from the saved list of enabled mods.
Headless Enhanced already skips the list when no mods are requested.

Choose **Media only** to keep the original graphics while testing sound or the
opening. Choose **Modded → Media** to combine the same settings with a texture
mix. **Reset to stock** clears media replacements and returns the sound character
and low-pass filter to the game settings. It leaves artwork choices intact.

| Audio packs | What changes |
| --- | --- |
| Stock | No XA streams or instrument banks are replaced. |
| XA | Voices, spells, scenes and opening audio use the mastered PCM sectors. |
| Banks | The game plays the original score and events using edited instrument and effect samples. |
| XA + banks | Both sources are enabled. |

An empty selection within an enabled family loads the whole installed set.
**Add XA** or **Add bank** narrows that family to the selected groups and packs.
Search for `bgm` to select the music bank family, or `bgm_bgmopn` for one bank.
Removing the last restriction returns to the complete set. Select **Stock** to
disable both families. **Refresh** rescans newly installed files.

The movie selector changes the opening picture independently of the XA sound.
Faithful, Detail and Anime provide 720p, 1080p and 1440p tiers. Selecting a
replacement shows the opening for this session, even if the game normally skips
it. The stock movie respects the game's skip setting.

In **Add-ons**, **Faithful Items** uses 4× reconstructions of the original shared
icons. **Illustrated Items** is a separate experimental redraw. Enabling one
disables the other. Local 32 × 32 RGBA edits in `edits/items/CATEGORY/ID.png`
belong to Illustrated Items.

**Save setup** keeps selected add-ons, display settings, edited scores and
texture overrides. **Export mix** shares the base artwork, texture overrides,
profile, optional item pack and active sound and opening choices. Engine,
disc and Game Data paths stay out of both files.
A portable mix excludes scripts, local files and score edits. Loading one
clears the previous setup’s media choices. Installed Illustrated Items edits
still apply when that pack is active in Play.

## Test local Game Data and dialogue edits

1. Save a [Game Data edit project](game-data.md). In **Play → Modded →
   Add-ons**, choose **Game Data JSON…** and select that file. Studio validates
   the current contents against the prepared tables before each launch. Use a
   unique pack ID. The 256-mod limit includes the profile, art and add-ons.
2. To test [edited dialogue](dialogue.md), choose **Game files → Folder** and
   select the complete extracted game folder created by the dialogue build.
   The folder replaces the disc input in **every** mode. **Original** still
   shows edited text from that folder. Choose **Disc image** or **Reset**
   to switch back to your original source.
3. Launch with a test memory card. The generated data pack is temporary.
   An ordinary windowed game can still save changes to your regular card.
   For an isolated test, start Studio with `BOF3_SAVE_DIR` pointing to an
   empty test folder, or set it for one command as below.

```sh
BOF3_SAVE_DIR="$HOME/dialogue-review/test-saves" python3 -m studio launch \
  --edition revamp --game-data "$HOME/dialogue-review/game-data.json" \
  --disc "$HOME/dialogue-review/game"
```

The two inputs work independently. **Clear** beside the JSON filename removes
the selection. Loading a setup or mix also clears it. **Original**, other
renderer comparisons and **Media only** ignore this selection. The CLI
rejects combining `--game-data` with `--control` or `--media-only`. Only
validated numeric edits are compiled into scripts. The JSON cannot supply
script code or reference a script file.

## Built-in packs and retired script packs

Controller haptics, post-battle recovery, shared training, master guard, tactical hard mode,
difficulty scaling curves, and the seven area atmosphere presets are built natively into Enhanced.
The legacy Luau script packs (`battle-chain`, `elite-affixes`, `seeded-remix`) and the standalone
`remaster.zip` kit have been retired in favor of built-in presets and the four active packs
(`languages.zip`, `brightmaps.zip`, `widescreen-hud.zip`, and optional `opening-60fps.zip`).

To inspect your own builds, run the following in the mods workspace:

```sh
python3 build.py build/check-packs --force
python3 tests/test_packs.py build/check-packs
python3 -m unittest discover -s tests
```

## Download a session

In web **Mix**, select **Item icons** and expand **Sound and opening**. Leave
an enabled audio family blank for the whole family or enter comma-separated
groups or exact IDs. Use **Reset sound and opening** to return to stock media.
**Import JSON** accepts a native Play mix. **Export JSON** saves a selection
for another Studio installation with matching packs.

**Download ZIP** checks the selected packs and includes the actual archives.
Extract into a new directory and run the command in `README.txt` from there,
substituting your Enhanced executable and game cue. Keep `media/` next to
`mods/` when included. Run `sha256sum -c SHA256SUMS.txt` to verify the files.
Without the server, export JSON and run `python3 -m studio mix recipe.json session.zip`
from the mods workspace.

Recipe version 1 keeps the original texture fields. Omit `media` for stock
sound and opening. Leave `addons` empty or choose a single item pack.
For example, this selection uses two XA groups, music banks and one magic
bank while keeping the original score.

```json
{
  "version": 1,
  "edition": "revamp",
  "profile": "balanced",
  "groups": ["title"],
  "addons": ["faithful-items"],
  "media": {
    "audio": "xa+banks",
    "xa": ["movie", "voice"],
    "banks": ["bgm", "bmagic_magic003"],
    "movie": "faithful",
    "tier": "1080",
    "character": "clear",
    "low_pass": "off"
  }
}
```

## Launch a large texture selection

Use `--textures-json PATH` for selections that would exceed the operating
system's command length limit. Supply a UTF-8 JSON object up to 12 MiB.
Its entries have the same shape as the `textures` field of an exported mix.

```json
{"16x16-0123456789abcdef": "hd"}
```

Replace the example key with a real key from a selected archive. Studio checks
every key and edition against the installed catalogs. Duplicate keys, unknown
editions and non-string values stop the launch.

```sh
python3 -m studio launch --edition revamp --textures-json selections.json
```

The file replaces repeated `--texture KEY=EDITION` arguments. You can combine
it with `--group` and `--mix`. Renderer controls and media-only launches reject
both forms. Enhanced receives the selected packs without the JSON file path.

## Launch from a terminal

Run from the mods workspace. The launcher and replays accept `--root DIR`,
`--binary FILE` and `--disc FILE` for one run. These flags take precedence over
environment variables. Use absolute paths when running from multiple directories.

| Variable | What it selects | Default |
| --- | --- | --- |
| `BOF3_MODPACKS_ROOT` | Studio library and edits | `~/bof3-tools` |
| `BOF3_ENHANCED_ROOT` | Enhanced source checkout containing `tools/route.py` | `../enhanced` |
| `BOF3_BINARY` | Enhanced executable for your platform | `build/linux-x64/bin/bof3-enhanced` under the checkout |
| `BOF3_DISC` | USA disc image, typically the cue file | A unique `*USA*.cue` in the local decomp project's `inputs/external` |
| `BOF3_TREE` | Extracted disc directory for compatible tools when `BOF3_DISC` is unset | None |

The checkout, executable and disc can be stored separately. Cast captures and
spell surveys verify an image file and ignore `BOF3_TREE`. Studio generates
missing replay routes from the checkout and keeps existing files in `build/routes`
so local changes survive.

Automated captures use a private settings directory and memory cards. They can
reuse the graphics driver's shader cache between runs. With a current Enhanced
build, a missed input deadline stops a headless run with exit code 2. Check
`log.txt` for the step and line number before changing the capture time.

```sh
export BOF3_ENHANCED_ROOT="$HOME/src/Enhanced"
export BOF3_BINARY="$HOME/Games/Enhanced/bof3-enhanced"
export BOF3_DISC="$HOME/Games/Disc/USA.cue"

python3 -m studio launch --control original
python3 -m studio launch --media-only --audio stock
python3 -m studio launch --media-only --audio xa+banks
python3 -m studio launch --media-only --xa movie --xa voice --bank bgm
python3 -m studio launch --media-only --xa xa-magic-01 --bank bmagic_magic003
python3 -m studio launch --edition faithful --group title --audio xa+banks \
  --movie faithful --opening-tier 1080 --addon faithful-items
```

Repeat `--xa` for the groups `magic`, `movie`, `scenes`, `voice` or individual
archive stems. Repeat `--bank` for family names or bank IDs. A group and one of
its members are included only once. If no audio preset is specified, the
individual selectors activate just the requested sources. Sound character
(`--audio-character off|warm|clear`) and filtering (`--low-pass on|off`) are
independent session settings. Omit these flags to inherit the game settings.

For a deliberately edited musical sequence, place its ZIP under `edits/music`
and select it under **Score edits**, or use `--score FILE`. A score edit is
independent of the instrument banks. It requires a build of Enhanced supporting
type 10 sequence replacements. A 48 kHz listening master does not replace a
sequence in the game.

## Installed files and verification

| Project path | Runtime route |
| --- | --- |
| `audio/packs/xa/index.json` and `xa-*.zip` beside it | Repeated Enhanced `--pack` mounts after byte count and SHA-256 checks |
| `audio/packs/banks/index.json`, `banks.zip` and `by-bank/*.zip` | Enhanced `--asset-pack` with the selected bank bodies |
| `edits/music/*.zip` | Optional sequence replacements in the same asset mount |
| `movies/{faithful,detail,anime}.zip` | Enhanced `--pack` with `--opening-tier` |
| `addons/{faithful-items,illustrated-items}.zip` | Explicitly selected Enhanced mods |

Enhanced accepts one asset mount. When several packs are selected, Studio
combines their verified entries into a temporary ZIP and removes it when the
game exits. Conflicting targets, unknown selections and damaged indexed bank
or XA payloads stop the launch. Enhanced checks the source entry sizes and
original hashes against the disc. Use **Original** to run without optional
packs, or **Reset to stock** to clear a missing media selection.

For a short local check with a fresh output directory, pass Enhanced flags after
the separator.

```sh
python3 -m studio launch --media-only --audio xa+banks --movie detail \
  --opening-tier 720 -- --headless --frames 640 --shot 140 \
  --audio-out /tmp/bof3-check.wav --out /tmp/bof3-check
```

Inspect `log.txt` for the mounted asset count, movie tier and repeated fields.
Use `report.json` to check the frame count and audio underruns. Compare the WAV
against a second run with `--audio stock` and the same movie settings. For a
bank-only comparison, run at least 2,700 VBlanks so the title music plays.
