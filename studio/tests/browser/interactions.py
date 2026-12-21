"""Exercise Rune's canvas controls against real browser clocks, uploads and audio buffers."""

import base64
import io
import json
import struct
import subprocess
import tempfile
import time
from pathlib import Path
from zipfile import ZipFile

from PIL import Image

# Canvas controls receive pointer coordinates in CSS pixels. Keep these tests at
# a fixed scale independently of the responsive navigation checks in rune.py.
AUDIO = """
const start = AudioBufferSourceNode.prototype.start;
window.played = [];
AudioBufferSourceNode.prototype.start = function(...args) {
    const {duration, sampleRate} = this.buffer;
    const audible = this.buffer.getChannelData(0).some(x => Math.abs(x) > 0.001);
    played.push({duration, sampleRate, audible, context: this.context, at: this.context.currentTime});
    return start.apply(this, args);
};
"""
STREAM = """
const startMedia = HTMLMediaElement.prototype.play;
HTMLMediaElement.prototype.play = function(...args) {
    window.stream = this;
    window.initialLevel = this.volume;
    return startMedia.apply(this, args);
};
"""
DELAY = """
const pull = window.fetch;
window.fetch = (url, ...opts) => {
    if (!String(url).endsWith("093.flac")) return pull(url, ...opts);
    return new Promise(resolve => {
        window.releaseSound = () => resolve(pull(url, ...opts));
    });
};
"""


def crop(page, box):
    with Image.open(io.BytesIO(page.screenshot())) as image:
        return image.convert("RGB").crop(box)


def until(page, condition, message, timeout=10):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if condition():
            return
        page.wait_for_timeout(80)
    raise AssertionError(message)


def wipe(page, _):
    def divider():
        # A long white line across several scan lines excludes white pixels in the portrait.
        image = crop(page, (430, 250, 1160, 620))
        columns = [
            x + 430
            for x in range(image.width)
            if all(min(image.getpixel((x, y))) >= 226 for y in (10, 40, 130, 320))
        ]
        return columns[0] if columns else -1

    def near(x):
        until(page, lambda: abs(divider() - x) <= 3, f"Wipe missed x={x}")

    near(800)
    page.mouse.click(585, 401)
    near(585)
    page.mouse.wheel(0, -216)
    page.mouse.move(972, 448)
    page.mouse.down()
    page.mouse.move(753, 402, steps=9)
    page.mouse.up()
    near(753)
    page.mouse.click(851, 161)
    positions = []
    end = time.monotonic() + 6.7
    while time.monotonic() < end:
        x = divider()
        if x >= 0:
            positions.append(x)
        page.wait_for_timeout(85)
    if not positions or not (
        505 <= min(positions) <= 565 and 1030 <= max(positions) <= 1090
    ):
        raise AssertionError(
            f"Wipe failed to traverse the fitted 524 px portrait {positions}"
        )
    page.mouse.click(637, 405)
    near(637)
    page.wait_for_timeout(400)
    near(637)


def model_files(folder):
    # The tetrahedron has a well-defined silhouette at any starting orbit.
    vertices = struct.pack("<12f", -1, 0, 0, 1, 0, 0, 0, 1.5, 0, 0, 0, 1)
    colors = bytes.fromhex("ff3322ff 44cc55ff 4499ffff eebb44ff")
    data = vertices + colors + struct.pack("<12H", 0, 1, 2, 0, 2, 3, 1, 3, 2, 0, 3, 1)
    model = {
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0}],
        "meshes": [
            {
                "primitives": [
                    {"attributes": {"POSITION": 0, "COLOR_0": 1}, "indices": 2}
                ]
            }
        ],
        "accessors": [
            {
                "bufferView": 0,
                "componentType": 5126,
                "type": "VEC3",
                "count": 4,
                "min": [-1, 0, 0],
                "max": [1, 1.5, 1],
            },
            {
                "bufferView": 1,
                "componentType": 5121,
                "type": "VEC4",
                "normalized": True,
                "count": 4,
            },
            {"bufferView": 2, "componentType": 5123, "type": "SCALAR", "count": 12},
        ],
        "bufferViews": [
            {"buffer": 0, "byteOffset": offset, "byteLength": size}
            for offset, size in [(0, 48), (48, 16), (64, 24)]
        ],
        "buffers": [{"byteLength": len(data)}],
    }
    meta = json.dumps(model).encode()
    meta += b" " * (-len(meta) % 4)
    header = struct.pack(
        "<4sIII4s", b"glTF", 2, 28 + len(meta) + len(data), len(meta), b"JSON"
    )
    (folder / "test.glb").write_bytes(
        header + meta + struct.pack("<I4s", len(data), b"BIN\0") + data
    )
    model["buffers"][0]["uri"] = "mesh.bin"
    (folder / "test.gltf").write_text(json.dumps(model))
    (folder / "mesh.bin").write_bytes(data)
    return data


def models(page, folder):
    data = model_files(folder)
    selected = []
    page.on("filechooser", lambda chooser: chooser.set_files(selected))

    def open_files(*names):
        selected[:] = [folder / name for name in names]
        page.mouse.click(1280, 74)
        page.wait_for_timeout(700)

    def mesh():
        return crop(page, (242, 187, 1330, 771)).tobytes()

    original = mesh()
    open_files("test.glb")
    until(page, lambda: mesh() != original, "GLB did not replace the game map")
    first = mesh()
    open_files("test.gltf", "mesh.bin")
    with page.expect_download(timeout=10000) as event:
        page.mouse.click(1390, 75)
    saved = folder / "saved.gltf"
    event.value.save_as(saved)
    uri = json.loads(saved.read_bytes())["buffers"][0]["uri"]
    if base64.b64decode(uri.split(",", 1)[1], validate=True) != data:
        raise AssertionError("Saved glTF changed the companion buffer")
    if mesh() != first:
        raise AssertionError("glTF and GLB render differently")
    open_files("saved.gltf")
    if mesh() != first:
        raise AssertionError("Saved model failed to reopen at the same camera")
    page.mouse.move(800, 440)
    page.mouse.down()
    page.mouse.move(981, 385, steps=12)
    page.mouse.up()
    page.wait_for_timeout(650)
    rotated = mesh()
    page.mouse.wheel(0, -270)
    page.wait_for_timeout(650)
    if first == rotated or rotated == mesh():
        raise AssertionError("Orbit or zoom did not change the mesh")


def played(page):
    # Firefox and WebKit can schedule a buffer while resume() is still pending.
    # Prove the audio clock advances before accepting any submitted samples.
    page.wait_for_function(
        """() => {
            const item = played.at(-1);
            return item && item.context.state === "running" &&
                item.context.currentTime >= item.at + 0.02;
        }""",
        timeout=10000,
    )
    item = page.evaluate(
        """() => {
            const {context, ...info} = played.at(-1);
            return {...info, state: context.state};
        }"""
    )
    if item["state"] != "running" or not item["audible"]:
        raise AssertionError(f"Expected running, audible playback {item}")
    return item["duration"]


def inferno(page, _, *, pause=False):
    page.wait_for_function("() => !!window.releaseSound")
    box = (490, 260, 1210, 680)
    still = crop(page, box)
    page.mouse.click(497, 799)
    page.wait_for_timeout(1000)
    if still.tobytes() == crop(page, box).tobytes():
        raise AssertionError("Inferno waited for the soundtrack")
    if pause:
        page.mouse.click(497, 799)
    page.evaluate("() => releaseSound()")
    if pause:
        page.wait_for_timeout(1200)
        if page.evaluate("played.length"):
            raise AssertionError("A late download restarted a paused cast")
    elif not 5 < played(page) < 10.3:
        raise AssertionError("Delayed audio did not join the 10.73 s cast in progress")


def audition(page, folder):
    formats = ("aiff", "mp3", "opus", "aac", "ogg", "m4a", "wav", "flac", "aif")
    files = []
    for extension in formats:
        path = folder / f"note.{extension}"
        subprocess.run(
            ["ffmpeg", "-v", "error", "-f", "lavfi", "-i", "sine=440:d=1", path],
            check=True,
        )
        files.append(path)
    with page.expect_file_chooser(timeout=10000) as event:
        page.mouse.click(736, 484)
    event.value.set_files(files)
    page.wait_for_timeout(1200)
    for i, extension in enumerate(formats):
        if i >= 2:
            page.mouse.click(430, 171 + i * 52)
            page.wait_for_timeout(580)
        page.evaluate("played.length = 0")
        page.mouse.click(637 if i == 1 else 554, 785)
        duration = played(page)
        if i == 0:
            page.wait_for_timeout(240)
        if not (0.25 < duration < 0.95 if i == 1 else 0.9 < duration < 1.1):
            raise AssertionError(f"{extension} played for {duration} s")


def library(page, _):
    def open_tool(x, expected):
        page.mouse.click(x, 252)
        page.wait_for_function(
            "route => location.hash === '#' + route", arg=expected, timeout=8000
        )

    def choose(file):
        with page.expect_response(lambda r: r.url.endswith("/" + file) and r.ok):
            page.evaluate(
                "path => location.hash = 'library?path=work/t2-prepared/' + path", file
            )
        page.wait_for_timeout(480)

    # Real streaming previews use HTML audio. Test mute before start and a
    # level change while playing, then check leaving the Library stops it.
    page.mouse.click(1231, 342)
    page.mouse.click(610, 342)
    page.wait_for_function(
        "() => window.stream && !stream.paused && stream.currentTime > 0.02"
    )
    if page.evaluate("initialLevel !== 0 || stream.volume !== 0"):
        raise AssertionError("Muted preview started at an audible level")
    page.mouse.click(1231, 342)
    page.wait_for_function("() => Math.abs(stream.volume - 0.65) < 0.01")
    page.mouse.click(1290, 342)
    page.wait_for_function("() => stream.volume > 0.1 && stream.volume < 0.5")
    open_tool(760, "music?id=BGM000%230")
    page.wait_for_function("() => stream.paused")
    choose("messages/world00_area024.json")
    open_tool(780, "dialogue?area=024")
    choose("data/encounters/world00_area024.json")
    open_tool(780, "data?table=enemies&area=024")
    choose("meshes/world00_area024.glb")
    open_tool(780, "field?area=024")
    choose("data/tables/weapons.json")
    body = (589, 381, 1000, 792)
    footer = (585, 845, 1190, 901)
    first, fixed = crop(page, body), crop(page, footer)
    page.mouse.move(770, 492)
    page.mouse.wheel(0, 600)
    until(
        page,
        lambda: crop(page, body).tobytes() != first.tobytes(),
        "JSON did not scroll",
    )
    page.wait_for_timeout(350)
    if crop(page, footer).tobytes() != fixed.tobytes():
        raise AssertionError("JSON editor scrolled over its footer")

    def download():
        with page.expect_download() as downloaded:
            page.mouse.click(1240, 341)
        artifact = downloaded.value
        if artifact.suggested_filename != "weapons.json":
            raise AssertionError("Unexpected JSON download name")
        return artifact.path().read_bytes()

    original = download()
    page.mouse.click(770, 534)
    page.keyboard.press("Control+a")
    sample = b'[{"editing":123}]'
    page.keyboard.insert_text(sample.decode())
    page.wait_for_timeout(240)
    if download() != sample:
        raise AssertionError("Draft download did not include the edited text")
    page.mouse.click(660, 383)
    page.keyboard.press("Control+z")
    page.wait_for_timeout(240)
    if download() != original:
        raise AssertionError("Undo did not restore the unchanged source file")
    open_tool(780, "data?table=weapons")


def timing(page, folder):
    """Edit a real hold, compare at one playhead and recover the original ZIP."""

    def download():
        with page.expect_download() as downloaded:
            page.mouse.click(1345, 478, delay=70)
        data = downloaded.value.path().read_bytes()
        page.wait_for_timeout(400)
        with ZipFile(io.BytesIO(data)) as archive:
            (name,) = (f for f in archive.namelist() if f.endswith(".json"))
            return data, name, json.loads(archive.read(name))

    page.mouse.click(1240, 513)
    page.wait_for_timeout(250)
    original, name, metadata = download()
    if metadata["frames"][0]["duration"] != 267:
        raise AssertionError("Unexpected original hold in Area 061")
    metadata["frames"][0]["duration"] = 834
    path = folder / Path(name).name
    path.write_text(json.dumps(metadata))
    page.mouse.move(1060, 75)
    with page.expect_file_chooser() as picker:
        page.mouse.click(1060, 75, delay=70)
    picker.value.set_files(path)
    page.wait_for_timeout(550)
    _, _, edited = download()
    if edited["meta"]["bof3"]["animations"][0]["ticks"][0] != 25:
        raise AssertionError("The Area 061 hold did not change from 8 to 25 ticks")

    # The second step begins later in the draft. The control is on step 3
    # at that instant. Examine only the images below the alignment buttons.
    stage = (219, 188, 1043, 815)
    page.mouse.click(1289, 439)
    page.wait_for_timeout(250)
    aligned = crop(page, stage).tobytes()
    page.mouse.click(1013, 123)
    until(
        page,
        lambda: crop(page, stage).tobytes() != aligned,
        "The control did not advance to the same elapsed time",
    )
    page.mouse.click(451, 76)
    page.wait_for_timeout(300)
    if download()[0] != original:
        raise AssertionError("Undo did not reproduce the original animation ZIP")


def check(browser, root, args, wait_for_shell):
    for name, route, test in (
        ("wipe", "textures", wipe),
        ("models", "maps?area=024", models),
        ("play", "effects?spell=93", inferno),
        ("pause", "effects?spell=93", inferno),
        ("audio", "compare", audition),
        ("timing", "field?area=061&scene=0&clip=0", timing),
        (
            "library",
            "library?path=work/t2-prepared/audio/music/BGM/country_living__bgm000_0.wav",
            library,
        ),
    ):
        page = browser.new_page(
            viewport={"width": 1440, "height": 884 if test is wipe else 904}
        )
        errors = []
        page.on("pageerror", lambda error, report=errors: report.append(str(error)))
        page.add_init_script(
            STREAM if test is library else AUDIO + (DELAY if test is inferno else "")
        )
        try:
            page.goto(root + "#" + route)
            wait_for_shell(page, args.static)
            page.wait_for_timeout(2200)
            with tempfile.TemporaryDirectory() as temp:
                if test is inferno:
                    test(page, Path(temp), pause=name == "pause")
                else:
                    test(page, Path(temp))
            if errors:
                raise AssertionError(errors[0])
            print(f"{name} interaction passed", flush=True)
        finally:
            if args.screenshots:
                page.screenshot(path=args.screenshots / f"interaction-{name}.png")
            page.close()
