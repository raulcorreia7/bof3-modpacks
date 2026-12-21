# Browser checks for Rune Studio

Use a private Studio project with the USA captures and prepared assets. The tests
open fresh browser contexts and exercise the same WebAssembly build as the LAN
editor. They leave the packs, project files and normal browser profile alone.

Run these commands from the mods checkout. Playwright and Pillow are separate
from the core Python tests. The interaction tests also need FFmpeg on PATH.
On Linux, use Playwright's browser dependencies and GStreamer media plug-ins
for WebKit. A system Chromium installation is detected automatically. Pass
`--chromium /path/to/chromium` to choose another one.

```sh
python3 -m venv build/browser-tests
build/browser-tests/bin/python -m pip install playwright pillow
build/browser-tests/bin/python -m playwright install chromium firefox webkit
```

Start the [editor](../../../docs/studio.md) with its watcher. For a build
installed without live reload, add `--static` to the checks below. It rejects
unexpected revision polling. Use `--base-url` for a trusted LAN address; use
HTTPS (or localhost) when the check needs WebGPU, since plain HTTP LAN pages
fall back to the CPU renderer.

```sh
runner=build/browser-tests/bin/python
suite=studio/tests/browser/rune.py
"$runner" "$suite" --base-url http://127.0.0.1:8787 --viewport laptop \
    --engine chromium --all-tools --interactions \
    --screenshots build/validation/browser-laptop
"$runner" "$suite" --engine firefox --viewport desktop --all-tools --interactions
"$runner" "$suite" --engine webkit --viewport mobile --all-tools
```

The basic check loads the editor, visits Area 024, Inferno and the library,
and checks their source requests. `--all-tools` follows the shared navigation
list and checks that every page paints. `--interactions` adds a fixed-size
desktop pass for the artwork-bounded wipe, mesh import, orbit, zoom, portable
glTF export, delayed and paused Inferno sound, and synchronized A/B playback
of nine generated audio files. It also checks Library volume and mute, opens
the matching music, dialogue, field and table records, scrolls and edits a
long JSON file, and checks the downloads before and after undo byte for byte.
The field test imports an edited hold for area 061. It checks the tick count,
compares the two playback clocks and requires undo to restore the original
PNG and timing archive byte for byte.

A running audio clock and nonzero decoded samples are required. This measures
playback in the browser, independent of the host's speaker volume.

Use a new private directory for each `--screenshots` run. It may contain
game artwork. Omit the option for a pass without retained images.
