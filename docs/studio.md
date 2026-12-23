# BOF3 Studio for Enhanced

Open **Showcase** for a guided comparison. To make a first mod, open
**Textures**, choose **Legacy 1×** on the left and **Revamp** on the right,
then export just the changed pack. [Mix & play](play.md) lets you combine
artwork, music, lighting and gameplay changes for a single session.

Studio uses one [Rust and Rune editor](../studio/native) on desktop and in
the browser. Bring your own USA disc. Keep extracted artwork, builds,
recordings and packs containing game data private.

## Open a project

Set `ROOT` to an existing project. To start from scratch, choose a new folder
and set `DISC` to your disc image or extracted game folder. Run these commands
from the repository root with Python 3.11 or newer, Pillow and NumPy.

```sh
ROOT="$HOME/bof3-tools-new"
export BOF3_MODPACKS_ROOT="$ROOT"
python3 -m studio project create "$ROOT" --disc "$DISC"
python3 -m studio project verify "$ROOT"
python3 -m studio pipeline status
```

Omit `--disc "$DISC"` for an empty project. You can import loose files in
**Projects** before extracting a disc. To attach a source later, run
`python3 -m studio project import "$ROOT" --disc "$DISC"`. The
[pipeline guide](pipeline.md) covers the extractors, model files and capture
tools. **Overview** reports which tools can open the data already present.

## Launch the editor

Build with Rust 1.100 or newer. Keep the Cargo lockfile with the project.
The Linux desktop launcher can open a folder, import a game, run pipeline
stages and start Enhanced locally.

```sh
python3 -m studio desktop --build --install --root "$ROOT"
"$ROOT/desktop/run-studio" --tab home
```

For the browser, install the WebAssembly target and the version of
`wasm-bindgen-cli` pinned by [Cargo.lock](../studio/native/Cargo.lock).
The app command prints the required version if the CLI is missing.

```sh
rustup target add wasm32-unknown-unknown
python3 -m studio app --root "$ROOT"
python3 -m studio serve --root "$ROOT"
```

Open [Studio on this computer](http://127.0.0.1:8787/app/). Projects with
texture catalogs start in Textures. Others start in Overview. Use
[Showcase](http://127.0.0.1:8787/app/#demo) to tour the available assets.

To use another computer, set `LAN_IP` to the server's private network
address and replace the serve command with the following one. Open
`https://LAN_IP:8787/app/` using that address and accept the browser's
self-signed certificate warning once. The server keeps that certificate in
`.studio/tls/`; pass `--cert` and `--key` to use an existing trusted
certificate instead. Use a trusted network because the server supplies project
assets and pack builders to connected clients. Firefox Release on Linux also
disables WebGPU by default: set `dom.webgpu.enabled` (and
`gfx.webgpu.ignore-blocklist` when the adapter is blocklisted) in
`about:config` and restart Firefox.

```sh
python3 -m studio serve --root "$ROOT" --bind 127.0.0.1 --bind "$LAN_IP" --watch
```

From the checkout, `./serve.py` runs the same server on `127.0.0.1` and the
detected private LAN address with HTTPS, using `$BOF3_MODPACKS_ROOT` or
`~/bof3-tools`. Pass extra options such as `--watch`, `--port` or `--bind`.

WebGPU draws Studio in the browser and needs a secure context: loopback
works over HTTP, while LAN addresses are served over HTTPS automatically.
Without WebGPU (for example Firefox on Linux, where WebGPU is off by default,
or a browser without WebGPU support), Rune falls back to CPU drawing and logs
`rune: the page draws on the CPU` in the console. Chrome, Chromium or Edge
with WebGPU enabled renders on the GPU.

Watch mode rebuilds the Rust app after source changes and refreshes the
catalog after a pipeline stage. A failed build leaves the last working app
available. Save pending edits before reloading. Use `--watch optimized` to
measure performance with the release profile. For a quick local compile
check, run `blaze check --locked` from `studio/native` if Blaze is installed.
Keep the lockfile when using Blaze 0.20261027.0. Its build script runner cannot
answer the target feature query in `cpufeatures` 0.3.2. The tested lockfile
uses 0.3.1 for that dependency. Cargo builds the release binaries. The [browser checks](../studio/tests/browser/README.md)
exercise all tools, comparison controls and synchronized audio in Chromium,
Firefox and WebKit.

## Find and compare assets

Press **Ctrl+K** to search tools, asset names and render keys. Try `Inferno`,
`Area 024`, a character name or an exact texture filename. Back and Forward
return to earlier selections. Use **Pin A** and **Pin B** to compare assets
across tools. **Compare** also accepts local files.

| Question | View |
| --- | --- |
| What did the artist draw? | **Legacy 1×** in Textures or Sprites. This view uses the original pixels. |
| What does the game render? | **Scenes** for matched captures or **Mix & play → Original** for a live control. |
| What do filters and lights change? | Select the same scene and artwork with a different display setting. Compare the changes separately before combining them. |
| Did the treatment change the spell? | [Effects](effects.md) for synchronized Live layers. Use Video for the battlefield and HUD. |
| Did the material or lighting change the model? | [Maps](models.md) for a shared camera. Legacy keeps its original colors and nearest sampling unless you opt in to changes. |
| Does the actor use the right pose? | [Field editor](archives.md#play-and-edit-an-area-animation) at `/app/#field?area=090&scene=2&clip=0`. Step, flip and wipe against the source before exporting a PK4. |
| What changes in the running game? | [Check a draft at 1×](archives.md#check-a-draft-at-1) and open **Scenes → Field edits**. |
| Is the difference audible? | Compare two recordings at the same time position or use the [Listening room](audio-research.md) for level-matched and blind trials. |

**Wipe** starts with a fixed picture. Click or drag inside the image to move
the divider. **Animate** sweeps the visible artwork with a small margin at
each edge. **Bounce** reverses direction and **Loop** restarts from the left.
Pause or drag to take control. **Pan** enables image movement and wheel zoom.
**Fit** returns to the whole image. The divider speed and media playback
speed are independent.

### Find the same shot

In **Scenes**, try `/app/#scenes?scene=area024&a=original&b=revamp` for a
field or `/app/#scenes?scene=56100&a=original&b=rework` for the party menu.
Use `/app/#scenes?setting=video.radiance_cascades` to isolate lighting.
A project with only setting captures can open this last view directly.

Two camera routes can reach the same area on the same tick. In **Composer**,
select the layer and choose **Open Scenes**. The resulting link includes the
camera route and the two selected views. Copy the full address to share it
with someone on the same project. An unavailable capture leaves the preview
empty. If an old composition matches several cameras, choose the intended
route from **Game scenes** before saving a new copy.

## Choose a workspace

| Workspace | Tasks |
| --- | --- |
| Overview and Showcase | Review project readiness, start a stage on desktop or walk through examples. |
| [Library](library.md), [Game files](archives.md) and [Duplicates](duplicates.md) | Follow an original archive and slot to its conversions. Separate exact repeats from recolors and shared outlines. |
| [Projects](projects.md) and Compare | Import files, keep revisions, restore work and export chosen source or processed files. |
| Textures, [Palettes](palettes.md) and [Workflows](model-selection.md) | Paint color, coverage and glow, edit indexed words or send a cropped asset through a selected upscaler. |
| [Sprites](sprite-previews.md), [Effects](effects.md) and Composer | Choose a character and animation, step a cast or layer motion, effects and a sound track. |
| [Maps](models.md), [Field editor](archives.md) and Scenes | Orbit a GLB, inspect a tile, change supported actors, encounters or exits, then inspect captures. |
| [Audio](audio.md), Music, [Listening room](audio-research.md) and Movies | Audition tracks and banks, edit MIDI notes and samples, compare masters or review the opening. |
| [Game data](game-data.md), [Dialogue](dialogue.md) and [Mix & play](play.md) | Change supported records, check message budgets and package a test session. |

Browser drafts live in the current site's IndexedDB under the project identity.
Export a **Source ZIP** before changing devices, browser profiles or server
addresses. An exported project can also carry revisions to desktop Studio.
Use the desktop build for operations that need the filesystem or game process.

## Build a mix

Start with Revamp for the interface and world, then try Rework on portraits.
The [20 editions](../studio/editions.json) cover different reconstruction
methods. Compare Bicubic with Faithful on silhouettes and check letters at
reading size. [Model selection](model-selection.md) covers the image tests.

Use **Exact keys** for a particular character, location or spell. **Full packs**
includes neighboring keys in the same archives. Check shared keys before
recoloring a character. A single draw can appear in more than one scene.

Keep Lossless JSON or CLUT for palette work and use PNG for a visual check.
For custom art, follow the [external touchup guide](touchup.md). The editor
can preview GLB materials and normal maps. Enhanced currently consumes cooked
overrides for supported game data and draw keys. A GLB preview alone does
not replace field geometry in the running game.

## Extend the editor

See [Extend Studio](extending-studio.md) to add a tool, route, stage or treatment and test both editor targets.

## Verify the result

Run `python3 -m studio pipeline verify` for the installed editions. Add
`--complete` for a full rebuild. Compare an original control and your mix
on the same camera and tick. Check moving edges, spell timing, legibility
and the music loop by ear before promoting an edit. Run the
[browser checks](../studio/tests/browser/README.md) against the served project.
