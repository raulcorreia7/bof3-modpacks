"""Optional browser regression check for the Rune Web Studio at /app/."""

import argparse
import io
import json
import re
import shutil
import sys
import time
from pathlib import Path
from urllib.parse import urlsplit, urlunsplit

from PIL import Image, ImageChops
from playwright.sync_api import Error, sync_playwright

STUDIO = Path(__file__).resolve().parents[2]
SIZES = {"desktop": (1440, 904), "laptop": (1280, 720), "mobile": (390, 844)}
CANVAS = "canvas[data-rune-canvas]"
TIMEOUT = 30000
HASH_TIMEOUT = 8000
MIN_CHANGE = 0.03
SETTLE_MS = 250

ROUTE_FIELD = "#field?area=024"
ROUTE_HOME = "#home"
ROUTE_EFFECTS = "#effects?spell=93"
ROUTE_LIBRARY = "#library"

FIELD_REQUESTS = (
    ("disc index", re.compile(r"/disc/index\.json$", re.IGNORECASE)),
    ("area 024 archive", re.compile(r"/AREA024\.EMI$", re.IGNORECASE)),
)
EFFECTS_REQUESTS = (
    ("spells index", re.compile(r"/spells/index\.json$")),
    ("casts index", re.compile(r"/casts/index\.json$")),
    ("items index", re.compile(r"/items/index\.json$")),
    ("spell draws", re.compile(r"/spells/draws\.json$")),
    ("spell palettes", re.compile(r"/palettes/spells\.json$")),
)
LIBRARY_REQUESTS = (("inventory catalog", re.compile(r"/catalog/inventory\.csv$")),)


def require(condition, detail):
    if not condition:
        raise AssertionError(detail)


def app_root(base):
    parts = urlsplit(base)
    if parts.scheme not in {"http", "https"} or not parts.netloc:
        raise ValueError("Use the http or https URL of a running Studio server")
    path = parts.path.rstrip("/")
    if not path.endswith("/app"):
        path += "/app"
    return urlunsplit((parts.scheme, parts.netloc, path + "/", "", ""))


def fresh_screenshot_folder(parser, value):
    if value is None:
        return None
    try:
        value.mkdir(parents=True, exist_ok=False)
    except FileExistsError:
        parser.error(f"Screenshot folder already exists {value}")
    except OSError as error:
        parser.error(f"Cannot create screenshot folder {value} {error}")
    return value


def paint(page):
    page.evaluate(
        "() => new Promise(done => requestAnimationFrame(() => "
        "requestAnimationFrame(() => done(true))))"
    )


def wait_for_shell(page, static):
    page.locator("main").wait_for(state="detached", timeout=TIMEOUT)
    canvas = page.locator(CANVAS).first
    canvas.wait_for(state="visible", timeout=TIMEOUT)
    require(page.title() == "BOF3 Studio", f"Unexpected page title {page.title()!r}")
    revision = page.locator("body").get_attribute("data-revision")
    if static:
        require(
            revision == "", "Static installation should have an empty reload marker"
        )
    else:
        require(
            revision
            and len(revision) == 24
            and all(c in "0123456789abcdef" for c in revision),
            "Missing or invalid watch revision",
        )
    bounds = canvas.bounding_box()
    require(bounds and min(bounds["width"], bounds["height"]) >= 300, "Small canvas")
    require(canvas.evaluate("c => c.width > 0 && c.height > 0"), "Empty canvas")


def wait_for_hash(page, expected, timeout=HASH_TIMEOUT):
    try:
        page.wait_for_function(
            "expected => window.location.hash === expected",
            arg=expected,
            timeout=timeout,
        )
    except Error as error:
        current = page.evaluate("() => window.location.hash")
        raise AssertionError(f"Expected hash {expected} but got {current!r}") from error


def wait_for_paths(page, responses, start, expected, timeout=TIMEOUT):
    deadline = time.monotonic() + timeout / 1000
    while True:
        paths = responses[start:]
        missing = [
            label
            for label, pattern in expected
            if not any(pattern.search(path) for path in paths)
        ]
        if not missing:
            return
        if time.monotonic() >= deadline:
            current = page.evaluate("() => window.location.hash")
            raise AssertionError(
                f"Missing requests {', '.join(missing)} at {current!r}"
            )
        page.wait_for_timeout(100)


def changed(current, previous):
    # The app is a canvas, so URL and request success alone cannot prove it painted.
    colors = current.quantize(colors=16).getcolors()
    if len(colors) < 4 or max(count for count, _ in colors) > 0.98 * 32 * 20:
        return False
    if previous is None:
        return True
    difference = ImageChops.difference(current, previous).convert("L")
    return sum(difference.histogram()[12:]) >= MIN_CHANGE * 32 * 20


def await_render(page, previous, folder, name):
    deadline = time.monotonic() + TIMEOUT / 1000
    ready = False
    while time.monotonic() < deadline:
        paint(page)
        shot = page.screenshot()
        with Image.open(io.BytesIO(shot)) as frame:
            sample = frame.convert("RGB").resize((32, 20), Image.Resampling.BOX)
        if changed(sample, previous):
            if ready:
                if folder is not None:
                    (folder / f"{name}.png").write_bytes(shot)
                print(f"{name} rendered", flush=True)
                return sample
            ready = True
        else:
            ready = False
        page.wait_for_timeout(SETTLE_MS)
    raise AssertionError(f"Canvas did not paint {name}")


def run_flow(browser, root, args):
    screenshots = args.screenshots
    width, height = SIZES[args.viewport]
    context = browser.new_context(
        viewport={"width": width, "height": height},
        device_scale_factor=1,
        locale="en-US",
        service_workers="block",
        accept_downloads=False,
    )
    page = context.new_page()
    page.set_default_timeout(TIMEOUT)
    errors = []
    responses = []
    cached_seeks = set()
    # Rune decodes offscreen, so no visible video node is required.
    page.add_init_script("""(() => {
        window.decoded = new Set();
        const create = document.createElement.bind(document);
        document.createElement = (...args) => {
            const node = create(...args);
            if (node instanceof HTMLVideoElement) node.addEventListener(
                'loadeddata', () => window.decoded.add(node.currentSrc));
            return node;
        };
    })()""")

    def on_response(response):
        path = urlsplit(response.url).path
        responses.append(path)
        if response.status == 206:
            request = response.request.headers.get("range", "")
            start = re.fullmatch(r"bytes=(\d+)-\d*", request)
            target = response.headers.get("content-range", "")
            if start and not target.startswith(f"bytes {start[1]}-"):
                errors.append(f"{path} returned {target} for {request}")
        if response.status >= 400:
            errors.append(f"HTTP {response.status} {path}")

    def on_failed(request):
        # Gecko cancels a channel to seek inside its cache. Require a decoded
        # frame from that exact URL before accepting the cancellation.
        if (
            request.failure == "NS_ERROR_PARSED_DATA_CACHED"
            and request.resource_type == "media"
        ):
            cached_seeks.add(request.url)
            return
        if request.failure not in (
            "net::ERR_ABORTED",
            "NS_BINDING_ABORTED",
            "Load request cancelled",
        ):
            errors.append(f"{request.failure} {request.url}")

    def on_request(request):
        if args.static and request.url.endswith("/app/revision.json"):
            errors.append("Unexpected reload poll in static installation")
        if request.method not in {"GET", "HEAD", "OPTIONS"}:
            errors.append(f"Unexpected {request.method} {request.url}")

    def on_console(message):
        if message.type == "error":
            errors.append(f"Console error {message.text}")

    page.on("pageerror", lambda error: errors.append(f"Page error {error}"))
    page.on("console", on_console)
    page.on("request", on_request)
    page.on("requestfailed", on_failed)
    page.on("response", on_response)
    page.on(
        "download",
        lambda download: errors.append(
            f"Unexpected download {download.suggested_filename}"
        ),
    )

    try:
        navigation = page.goto(root + ROUTE_FIELD, wait_until="load", timeout=TIMEOUT)
        require(
            navigation is not None and navigation.status == 200,
            f"Studio shell returned HTTP {navigation.status if navigation else 'none'}",
        )
        wait_for_shell(page, args.static)
        wait_for_hash(page, ROUTE_FIELD)
        wait_for_paths(page, responses, 0, FIELD_REQUESTS)
        field = await_render(page, None, screenshots, "field-area-024")
        page.evaluate("() => { location.hash = '#home'; }")
        wait_for_hash(page, ROUTE_HOME)
        home = await_render(page, field, screenshots, "home")

        start = len(responses)
        page.locator(CANVAS).first.focus()
        page.keyboard.press("Control+k")
        paint(page)
        page.keyboard.type("inferno", delay=35)
        paint(page)
        page.keyboard.press("Enter")
        wait_for_hash(page, ROUTE_EFFECTS)
        wait_for_paths(page, responses, start, EFFECTS_REQUESTS)
        effects = await_render(page, home, screenshots, "effects-spell-93")

        start = len(responses)
        page.evaluate("() => { location.hash = '#library'; }")
        wait_for_hash(page, ROUTE_LIBRARY)
        wait_for_paths(page, responses, start, LIBRARY_REQUESTS)
        library = await_render(page, effects, screenshots, "library")

        page.go_back()
        wait_for_hash(page, ROUTE_EFFECTS)
        previous = await_render(page, library, screenshots, "back-effects")
        if args.all_tools:
            for tool in json.loads((STUDIO / "navigation.json").read_bytes()):
                name = tool["id"]
                if name in {"home", "effects", "library", "field"}:
                    continue
                page.evaluate("id => { location.hash = id; }", name)
                wait_for_hash(page, "#" + name)
                if name == "movies":
                    page.wait_for_function(
                        "() => [...window.decoded].some(url=>url.includes('/movies/'))"
                    )
                previous = await_render(page, previous, screenshots, name)

        decoded = page.evaluate("() => [...window.decoded]")
        for url in cached_seeks.difference(decoded):
            errors.append(f"Unresolved video seek {url}")
        require(not errors, "Browser reported errors " + " | ".join(errors[:4]))
    except (AssertionError, Error) as error:
        if screenshots is not None:
            try:
                page.screenshot(path=str(screenshots / "failure.png"))
            except Error:
                pass
        if errors and "Browser reported errors" not in str(error):
            raise AssertionError(
                f"{error} Browser errors {' | '.join(errors[:4])}"
            ) from error
        raise
    finally:
        context.close()


def main():
    parser = argparse.ArgumentParser(
        description="Optional browser regression check for the Rune Web Studio."
    )
    parser.add_argument("--base-url", default="http://127.0.0.1:8787")
    parser.add_argument(
        "--static", action="store_true", help="Verify a build installed without --watch"
    )
    parser.add_argument(
        "--interactions",
        action="store_true",
        help="Exercise wipe, glTF and audio controls at a fixed desktop viewport",
    )
    parser.add_argument("--all-tools", action="store_true", help="Visit every tool")
    parser.add_argument(
        "--engine", choices=("chromium", "webkit", "firefox"), default="chromium"
    )
    parser.add_argument("--viewport", choices=SIZES, default="desktop")
    parser.add_argument("--chromium", default=shutil.which("chromium"))
    parser.add_argument(
        "--screenshots",
        type=Path,
        help="New private folder for route and failure screenshots",
    )
    args = parser.parse_args()
    try:
        root = app_root(args.base_url)
    except ValueError as error:
        parser.error(str(error))
    fresh_screenshot_folder(parser, args.screenshots)

    try:
        with sync_playwright() as playwright:
            options = {}
            if args.engine == "chromium":
                options.update(
                    executable_path=args.chromium, args=["--enable-unsafe-swiftshader"]
                )
            browser = getattr(playwright, args.engine).launch(**options)
            try:
                run_flow(browser, root, args)
                if args.interactions:
                    from interactions import check

                    check(browser, root, args, wait_for_shell)
            finally:
                browser.close()
    except (AssertionError, Error, ValueError) as error:
        detail = str(error).split("Aria snapshot:")[0].strip()
        print("rune check failed", detail, flush=True)
        return 1
    print("rune check passed", flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
