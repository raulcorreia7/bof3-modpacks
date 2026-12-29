"""Serve selected Studio assets and cook downloadable packs on loopback or a trusted LAN.

Private LAN binds use HTTPS so browsers expose WebGPU to the editor.
"""

import argparse
import base64
import csv
import gzip
import hashlib
import ipaddress
import json
import os
import re
import shutil
import socket
import ssl
import subprocess
import sys
import tempfile
import time
from contextlib import ExitStack, nullcontext
from functools import cache, lru_cache, partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from io import BytesIO, StringIO
from pathlib import Path
from threading import BoundedSemaphore, Event, Thread
from urllib.parse import parse_qs, quote, unquote, urlsplit
from zipfile import BadZipFile, ZipFile, ZipInfo

from .actors.character_packs import build as build_character_pack
from .app import BUNDLE_LOCK
from .artwork.palettes import build as build_palette_pack
from .desktop import TABS
from .paths import studio_root
from .project import browser
from .project.disc import SOURCE as DISC_SOURCE
from .project.game_data import unique
from .project.mix import build as build_mix
from .rendering.comparison import MODES
from .rendering.effects import CAST, SPELL
from .styles import EDITIONS, edition_root
from .textures import cook, dimensions

COOK_SLOTS = BoundedSemaphore(2)
GENERATION = os.urandom(16)
MAX_PNG = 16 * 1024**2
WASM = "app/studio_bg.wasm"
LAYERS = ("render", "brightmaps", "coverage")

NETWORKS = tuple(
    ipaddress.IPv4Network(cidr)
    for cidr in ("127.0.0.0/8", "10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16")
)
KEY = r"[1-9][0-9]{0,3}x[1-9][0-9]{0,3}-[a-f0-9]{16}"
SAMPLE = r"(?:party|lettering|menus|title|map|terrain|battle|woods)"
PREPARED = re.compile(
    r"work/t2-prepared/(?:"
    r"sprites/\w+/(?:s\d+_frames/\d+\.png|s\d+\.(?:png|json))|"
    r"audio/(?:(?:xa-cues/(?:BMAG_XA|SCE_XA)|music/BGM|movie|cdda)/[a-z0-9_-]+|banks/[a-z0-9_]+/samples/vag[0-9]{3})\.wav|"
    r"audio/(?:music/BGM/[a-z0-9_-]+\.(?:mid|sf2|seq\.json)|banks/[a-z0-9_]+/bank\.(?:sf2|vab\.json)|"
    r"(?:catalog|music/index|cdda/track02|movie/capcom30)\.json|xa-cues/(?:BMAG_XA|SCE_XA)/[a-z0-9_-]+\.cue\.json)|"
    r"ui/fonts/(?:ascii|digits|message|small)\.(?:bdf|fnt|h)|style_anchor\.png|fmv/capcom30\.(?:mkv|str\.json)|"
    r"(?:terrain|sprites|portraits|vfx|ui)/(?:[\w-]+/)*[\w-]+\.gpl|"
    r"(?:terrain|ui|vfx)/(?:[\w-]+/)*[\w-]+\.json|portraits/\w+/sheet\.json|"
    r"meshes/world\d+_area\d+\.(?:area|layout)\.json|"
    r"meshes/world\d+_area\d+\.glb|"
    r"data/(?:tables|encounters)/[\w-]+\.json|"
    r"messages/[\w-]+\.json|"
    r"(?:terrain|palettes|ui|portraits|vfx)/(?:[\w-]+/)*[\w-]+\.png)"
)
PUBLIC = re.compile(
    "|".join(
        (
            rf"disc/(?:index\.json|{DISC_SOURCE.pattern})",
            r"draw-stream/(?:index\.json|[0-9]{3}\.(?:json|flac)|textures/[1-9][0-9]*x[1-9][0-9]*-[0-9a-f]{16}\.png)",
            r"enemy-sources\.json",
            r"duplicates/(?:index\.json|(?:textures|cells|animations|audio|files)\.(?:json|csv))",
            r"app/revision\.json|studio-index\.json",
            r"app/Inter-(?:(?:Regular|Medium|SemiBold)\.ttf|LICENSE\.txt)",
            r"app/(?:studio\.svg|index\.html|studio\.js|studio_bg\.wasm|snippets/[\w-]+/(?:[\w-]+/)*[\w.-]+\.js)",
            r"app/catalog/(?:(?:bindings|data|dialogue)/index\.json|files\.json|originals/textures\.json|frames/(?:index|[a-z0-9_]+-s[0-9]+/frames)\.json)",
            r"scenes/index\.json|palettes/sheets\.json",
            r"gallery-core\.json",
            r"index\.html|gallery(?:-core|-characters)?\.js|studio\.svg|(?:viewer|studio)\.(?:js|css)",
            r"(?:demo|editor|mix|toggles|effects|characters|palettes|movies|composer|projects|data|dialogue)\.(?:js|css|html)",
            r"(?:bindings|data|dialogue)/index\.js",
            r"music/(?:index\.html|music\.(?:css|js)|tracks\.(?:json|js))",
            r"movies/(?:index\.(?:js|json)|opening\.(?:flac|vtt)|strip\.png|(?:faithful|detail|anime)\.(?:webm|mkv|pk4))",
            r"casts/clips/(?:revamp/)?[0-9]{3}\.(?:webm|mp4|png)",
            r"casts/thumbs/[0-9]{3}\.webp",
            r"palettes/(?:(?:index|spells)\.(?:js|json)|files/[a-z0-9_]+\.(?:clut|json|gpl|pal|png))",
            r"palettes/swatches\.json|palettes/records/[0-9a-f]{64}\.(?:js|json)",
            r"spells/draws\.(?:js|json)",
            r"catalog/capcom30\.webm|aseprite/\w+-s\d+\.aseprite",
            r"audio/masters/(?:engine/[0-9a-f]{64}\.wav|master/[0-9a-f]{64}\.flac)",
            r"audio/packs/xa/xa-[a-z0-9-]+\.pk4|audio/packs/banks/(?:banks|by-bank/[a-z0-9_-]+)\.pk4",
            r"(?:items|spells|casts)/index\.js|(?:casts|spells)/index\.json",
            r"items/items\.(?:js|css)",
            rf"casts/{CAST}|spells/{SPELL}",
            r"catalog/catalog\.(?:css|js)|audio/(?:audio\.(?:css|js)|tracks\.(?:json|js))",
            r"toggles/(?:index\.(?:js|json)|images/[a-f0-9]{64}\.png)",
            r"characters\.json|models\.(?:js|css|html|LICENSE\.txt)|relief/area[0-9]{3}\.glb",
            r"items/(?:index\.(?:html|json)|contact\.png|(?:faithful|illustrated)-items\.pk4|source/[a-z-]+\.svg|(?:faithful|original|preview|media/items)/[0-4]/[1-9][0-9]?\.png)",
            rf"scenes/studio/(?:{'|'.join(TABS)})\.png",
            rf"sprite-editions/(?:{'|'.join(EDITIONS)})/\w+-s\d+/\d+\.png",
            rf"editions/(?:{'|'.join(EDITIONS)})/(?:coverage|brightmaps)/{KEY}\.png",
            r"(?:catalog|workflows|audio)/index\.html",
            r"scenes/[\w-]+/[ab]-\d+\.png",
            rf"scenes/story/(?:disc|sharp|{'|'.join(MODES)})-\d+\.png",
            r"frames/\w+-s\d+/(?:\d+\.png|frames\.json)",
            r"maps/area\d+/area\d+\.glb|materials/area\d+\.glb",
            rf"scenes/field4x/area[0-9]{{3}}/(?:{'|'.join(MODES)})\.png",
            rf"scenes/icons/{KEY}\.png",
            rf"editions/(?:{'|'.join(EDITIONS)})/packs/catalog\.json",
            rf"(?:originals|brightmaps)/faithful-[a-z0-9-]+/{KEY}\.png",
            rf"editions/(?P<style>{'|'.join(EDITIONS)})/(?:packs/(?P=style)-[a-z0-9-]+\.pk4|upscaled/(?P=style)-[a-z0-9-]+/{KEY}\.png)",
            r"audio/(?:metrics\.json|(?:music|movie|magic00|s_xa00|voice)/(?:original|presence|warmth)\.wav)",
            rf"workflows/(?:source/)?{SAMPLE}\.png",
            r"workflows/(?:metrics|inventory|failures|templates)\.json|workflows/(?:metrics\.js|workflows\.(?:js|css))|studio-(?:index|keys)\.js",
            r"listening\.(?:html|css|js)|listening/(?:index\.(?:json|js)|(?:music|xa|sfx|voice)-[123]/(?:source|studio|(?:hiss-)?(?:fft|wavelet|voice-net|voice-blend|general-net)|hiss|hiss-studio|bandlimited|flash|flash-high|sa3-codec)\.flac)",
        )
    )
)


def bind_address(value):
    try:
        address = ipaddress.IPv4Address(value)
    except ipaddress.AddressValueError as exc:
        raise argparse.ArgumentTypeError("Use a numeric IPv4 address") from exc
    if not any(address in network for network in NETWORKS):
        raise argparse.ArgumentTypeError("Choose loopback or a private LAN address")
    return str(address)


def lan_address():
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as probe:
        try:
            probe.connect(("192.0.2.1", 9))
            address = probe.getsockname()[0]
        except OSError:
            return None
    try:
        ip = ipaddress.IPv4Address(address)
    except ValueError:
        return None
    return address if any(ip in network for network in NETWORKS[1:]) else None


def checked_file(root, path):
    # Even aliases within the project could expose saves under a public filename.
    if (
        not path.is_relative_to(root)
        or path.resolve(strict=True) != path
        or not path.is_file()
    ):
        raise ValueError("Invalid asset")
    return path


def edit_layers(data, layer):
    if layer == "bundle":
        encoded = json.loads(data)
        if not isinstance(encoded, dict) or not encoded or encoded.keys() - set(LAYERS):
            raise ValueError("Invalid bundle")
        for name, value in encoded.items():
            if not isinstance(value, str):
                raise TypeError("Expected base64 PNG data")
            png = base64.b64decode(value, validate=True)
            if not 0 < len(png) <= MAX_PNG:
                raise ValueError("Invalid PNG size")
            yield name, png
    elif layer in LAYERS and 0 < len(data) <= MAX_PNG:
        yield layer, data
    else:
        raise ValueError("Invalid layer")


def build_edit(root, edition, key, data, layer="render"):
    if edition not in EDITIONS:
        raise ValueError("Invalid edition")
    dimensions(key)
    root = root.resolve()
    packs = edition_root(root, edition) / "packs"
    records = json.loads(checked_file(root, packs / "catalog.json").read_text())[
        "packs"
    ]
    owner = next((r["file"] for r in records if key in r["textures"]), None)
    if not owner or not re.fullmatch(edition + r"-[a-z0-9-]+\.pk4", owner):
        raise ValueError("Unknown render key")
    with tempfile.TemporaryDirectory() as work:
        base = Path(work) / "base"
        base.mkdir()
        shutil.copyfile(checked_file(root, packs / owner), base / owner)
        for name, png in edit_layers(data, layer):
            folder = Path(work) if name == "render" else Path(work) / name
            folder.mkdir(exist_ok=True)
            (folder / f"{key}.png").write_bytes(png)
        result = Path(work) / "result"
        cook(base, Path(work), result, optimize=True)
        return owner, (result / owner).read_bytes()


def public_catalog(root, javascript):
    # Rebuild both indexes from the public subset. The originals include disc files.
    path = checked_file(root, root / "catalog/inventory.csv")

    # A sprite sheet may have thousands of frames. Check each local directory
    # once per export and never follow a link through a prepared asset folder.
    @cache
    def names(parent):
        folder = root / parent
        if folder.resolve() != folder or not folder.is_dir():
            return set()
        with os.scandir(folder) as files:
            return {f.name for f in files if f.is_file(follow_symlinks=False)}

    def available(rows):
        for row in rows:
            if len(row) == 9 and row[0] == "Prepared" and PREPARED.fullmatch(row[7]):
                parent, name = row[7].rsplit("/", 1)
                if name in names(parent):
                    if javascript:
                        row[-1] = int(row[-1])
                    yield row

    with path.open(newline="", encoding="utf-8") as source:
        reader = csv.reader(source)
        header = next(reader)
        if javascript:
            rows = json.dumps(list(available(reader)), separators=(",", ":"))
            return ("const files=" + rows + ";").encode()
        output = StringIO()
        writer = csv.writer(output)
        writer.writerow(header)
        writer.writerows(available(reader))
        return output.getvalue().encode()


def workflow_file(root, name):
    # The generated comparison has its own sample outputs under each model's edits/.
    metrics = json.loads(
        checked_file(root, root / "workflows/metrics.json").read_text()
    )
    for model, samples in metrics.items():
        if not re.fullmatch(r"[\w-]+", model):
            continue
        if name == f"workflows/{model}.json":
            return True
        for sample, (file, _) in samples.items():
            if not re.fullmatch(SAMPLE, sample) or not re.fullmatch(
                KEY + r"\.png", file
            ):
                continue
            if name in (
                f"workflows/{model}/{sample}.preview.png",
                f"workflows/{model}/{sample}.comfy.zip",
                f"workflows/{model}/edits/{file}",
            ):
                return True
    return False


def asset(root, name):
    if name in ("catalog/files.js", "catalog/inventory.csv"):
        return BytesIO(public_catalog(root, name.endswith(".js")))
    if not (
        PUBLIC.fullmatch(name)
        or PREPARED.fullmatch(name)
        or (name.startswith("workflows/") and workflow_file(root, name))
    ):
        raise ValueError("Private file")
    path = checked_file(root, root / name)
    if path.suffix == ".json":
        raw = path.read_bytes()
        if (
            name.startswith("palettes/records/")
            and hashlib.sha256(raw).hexdigest() != path.stem
        ):
            raise ValueError("Palette record digest mismatch")
        text = json.dumps(json.loads(raw, object_pairs_hook=unique), ensure_ascii=False)
        if re.search(r'"(?:/(?!")|[A-Za-z]:[\\/]|\\\\|~/)|/(?:home|Users|tmp)/', text):
            raise ValueError("Private metadata")
        return BytesIO(raw)
    return path.open("rb")


def image_batch(root: Path, query: str):
    """Bundle a bounded list of already public images, preserving the original PNGs."""
    if len(query) > 8192:
        raise ValueError("Preview list is too long")
    params = parse_qs(
        query, keep_blank_values=True, strict_parsing=True, max_num_fields=64
    )
    paths = params.get("p", [])
    if set(params) != {"p"} or not paths or len(paths) != len(set(paths)):
        raise ValueError("Expected distinct image paths")
    if any(
        not path.endswith(".png")
        or len(path) > 192
        or not path.isascii()
        or not (PUBLIC.fullmatch(path) or PREPARED.fullmatch(path))
        for path in paths
    ):
        raise ValueError("Unknown preview image")
    limit = 8 * 1024**2
    output = BytesIO()
    with ZipFile(output, "w") as archive:
        for path in paths:
            try:
                stream = checked_file(root, root / path).open("rb")
            except FileNotFoundError:
                # A partially installed edition may rely on the original art.
                continue
            with stream:
                data = stream.read(limit + 1)
            if len(data) > limit:
                raise ValueError("Images exceed the preview size limit")
            archive.writestr(ZipInfo(path), data)
            limit -= len(data)
    output.seek(0)
    with output.getbuffer() as data:
        return output, len(data), etag(data, "preview"), False


def wants_gzip(header):
    for spec in header.lower().split(","):
        encoding, _, quality = spec.strip().partition(";")
        if encoding.strip() == "gzip":
            if not quality:
                return True
            try:
                return float(quality.strip().removeprefix("q=")) > 0
            except ValueError:
                return False
    return False


def version(info):
    return info.st_dev, info.st_ino, info.st_size, info.st_mtime_ns, info.st_ctime_ns


def etag(data, coding):
    return f'"{coding}-{hashlib.sha256(data).hexdigest()}"'


def not_modified(headers, tag):
    # If-None-Match uses weak comparison. Generated tags never contain commas.
    return any(
        item.strip().removeprefix("W/") in ("*", tag)
        for header in headers.get_all("If-None-Match", [])
        for item in header.split(",")
    )


def _compressed(root, name, stamp):
    # Compress only the sanitized response, never a private catalog on disk.
    with asset(root, name) as stream:
        level = 6 if name == WASM else 2
        data = gzip.compress(stream.read(), compresslevel=level, mtime=0)
        return data, etag(data, "gzip")


# Large catalogs should not evict the application while another client opens it.
compressed = lru_cache(maxsize=12)(_compressed)
compressed_wasm = lru_cache(maxsize=1)(_compressed)


def representation(root, name, gzip_allowed):
    if gzip_allowed and name.endswith(
        (".js", ".css", ".html", ".json", ".csv", ".ttf", ".wasm")
    ):
        source = "catalog/inventory.csv" if name == "catalog/files.js" else name
        info = checked_file(root, root / source).stat()
        wasm = name == WASM
        limit = 96 if wasm else 48
        if 8192 <= info.st_size <= limit * 1024**2:
            # Dynamic workflow permissions can change independently of this file.
            if (
                name.startswith("workflows/")
                and not PUBLIC.fullmatch(name)
                and not workflow_file(root, name)
            ):
                raise ValueError("Private workflow")
            compress = compressed_wasm if wasm else compressed
            data, tag = compress(root, name, version(info))
            return BytesIO(data), len(data), tag, True
    stream = asset(root, name)
    if isinstance(stream, BytesIO):
        # A catalog or JSON response is derived from the validated public content.
        with stream.getbuffer() as data:
            return stream, len(data), etag(data, "identity"), False
    # Bind length and version to the open file even if a rebuild replaces its path.
    info = os.fstat(stream.fileno())
    token = GENERATION + repr(version(info)).encode("ascii")
    return stream, info.st_size, etag(token, "file"), False


def byte_range(header, size):
    """Translate a single HTTP media range into a half-open interval."""
    spec = re.fullmatch(r"bytes=([0-9]{0,20})-([0-9]{0,20})", header.strip())
    if not spec or not any(spec.groups()):
        raise ValueError("Invalid byte range")
    first, last = spec.groups()
    if first:
        start = int(first)
        end = min(size, int(last) + 1) if last else size
    else:
        start, end = max(0, size - int(last)), size
    if start >= end:
        raise ValueError("Range outside file")
    return start, end


class Editor(SimpleHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    timeout = 20
    disable_nagle_algorithm = True

    def allowed(self):
        ip, port = self.server.server_address[:2]
        if not any(
            ipaddress.ip_address(self.client_address[0]) in net for net in NETWORKS
        ):
            return False
        secure = getattr(self.server, "tls", False)
        scheme = "https" if secure else "http"
        default_port = 443 if secure else 80
        hosts = self.headers.get_all("Host", [])
        names = [ip, "localhost"] if ip == "127.0.0.1" else [ip]
        if len(hosts) != 1 or hosts[0] not in {
            name if port == default_port else f"{name}:{port}" for name in names
        }:
            return False
        host = hosts[0]
        origins = self.headers.get_all("Origin", [])
        return origins == [f"{scheme}://{host}"] or (
            not origins and self.command in ("GET", "HEAD")
        )

    def has_app(self):
        with BUNDLE_LOCK:
            return (Path(self.directory) / "app/.rune-studio").is_file()

    def log_request(self, code="-", size="-"):
        if self.path != "/app/revision.json" or code not in (200, 304):
            super().log_request(code, size)

    def send_response(self, code, message=None):
        super().send_response(code, message)
        cacheable = self.command in ("GET", "HEAD") and code in (200, 206, 304)
        self.send_header(
            "Cache-Control", "private, no-cache" if cacheable else "no-store"
        )

    def end_headers(self):
        # A refused write can leave unread bytes on the socket. Reuse only
        # bodyless reads, even when a client asks for persistent connections.
        if not self.close_connection and (
            self.command not in ("GET", "HEAD")
            or "Content-Length" in self.headers
            or "Transfer-Encoding" in self.headers
        ):
            self.send_header("Connection", "close")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Cross-Origin-Resource-Policy", "same-origin")
        super().end_headers()

    def send_head(self):
        if not self.allowed():
            self.send_error(403)
            return None
        ranges = self.headers.get_all("Range", [])
        gzip_allowed = not ranges and wants_gzip(
            self.headers.get("Accept-Encoding", "")
        )
        try:
            url = urlsplit(self.path)
            name = unquote(url.path.removeprefix("/"))
            if not name or name.endswith("/"):
                name += "index.html"
            if (
                name.endswith(".html")
                and not name.startswith("app/")
                and PUBLIC.fullmatch(name)
                and self.has_app()
            ):
                # Rune resolves aliases from old file:// bookmarks, including items.
                tool = (
                    ""
                    if name == "index.html"
                    else name.removesuffix("/index.html").removesuffix(".html")
                )
                location = "/app/" + ("#" + tool if tool else "")
                if url.query:
                    location += "?" + quote(url.query, safe="&=+%-._:")
                self.send_response(307)
                self.send_header("Location", location)
                self.send_header("Content-Length", "0")
                self.end_headers()
                return None
            if name == "favicon.ico":
                name = "app/studio.svg" if self.has_app() else "studio.svg"
            # A watched build replaces the whole bundle. Keep open responses streaming
            # while synchronizing only the file lookup with the directory swap.
            root = Path(self.directory).resolve()
            if name == "preview/images.zip":
                stream, size, tag, encoded = image_batch(root, url.query)
            else:
                with BUNDLE_LOCK if name.startswith("app/") else nullcontext():
                    stream, size, tag, encoded = representation(
                        root, name, gzip_allowed
                    )
        except (ValueError, OSError, RuntimeError, StopIteration, TypeError):
            self.send_error(404)
            return None
        if not_modified(self.headers, tag):
            stream.close()
            self.send_response(304)
            self.send_header("ETag", tag)
            self.send_header("Vary", "Accept-Encoding")
            self.end_headers()
            return None

        # If-Range needs one exact strong tag. We do not advertise second-
        # precision dates: a pack may be regenerated twice within a second.
        validators = self.headers.get_all("If-Range", [])
        start, end = 0, size
        if ranges and (not validators or validators == [tag]):
            try:
                start, end = byte_range(",".join(ranges), size)
            except ValueError:
                stream.close()
                self.send_response(416)
                self.send_header("Content-Range", f"bytes */{size}")
                self.send_header("Content-Length", "0")
                self.end_headers()
                return None
            stream.seek(start)
            self.send_response(206)
            self.send_header("Content-Range", f"bytes {start}-{end - 1}/{size}")
        else:
            self.send_response(200)
        self.remaining = end - start
        self.send_header("ETag", tag)
        if encoded:
            self.send_header("Content-Encoding", "gzip")
        self.send_header("Vary", "Accept-Encoding")
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("Content-Type", self.guess_type(name))
        self.send_header("Content-Length", str(self.remaining))
        self.end_headers()
        return stream

    def copyfile(self, source, outputfile):
        try:
            start = source.tell()
            if isinstance(source, BytesIO):
                with source.getbuffer() as data:
                    outputfile.write(data[start : start + self.remaining])
            elif self.remaining:
                # socket.sendfile falls back to socket.send where unsupported.
                outputfile.flush()
                sent = self.connection.sendfile(
                    source, offset=start, count=self.remaining
                )
                if sent != self.remaining:
                    self.close_connection = True
        except (
            BrokenPipeError,
            ConnectionResetError,
            ConnectionAbortedError,
            TimeoutError,
        ):
            # Browsers cancel outstanding ranges on seek or selection change.
            self.close_connection = True

    def do_POST(self):
        if not self.allowed():
            self.send_error(403)
            return
        if not COOK_SLOTS.acquire(blocking=False):
            self.send_error(503, "Pack builder busy")
            return
        try:
            target = urlsplit(self.path)
            root = Path(self.directory).resolve()
            if target.path == "/api/game-data" and not target.query:
                from .project.game_data import cook

                recipe = json.loads(
                    self.body("application/json", 2 * 1024**2), object_pairs_hook=unique
                )
                self.download("game-data.pk4", BytesIO(cook(root, recipe)))
            elif target.path.startswith("/workspace/"):
                options = parse_qs(
                    target.query, strict_parsing=True, keep_blank_values=True
                )
                if target.path == "/workspace/process":
                    stream = browser.preview(
                        root, options, self.body("image/png", MAX_PNG)
                    )
                    self.download("preview.png", stream, "image/png")
                elif target.path == "/workspace/export":
                    recipe = json.loads(self.body("application/json", 32 * 1024**2))
                    with tempfile.TemporaryDirectory() as work:
                        result = browser.export(root, options, recipe, Path(work))
                        with result.open("rb") as stream:
                            self.download(result.name, stream)
                else:
                    raise ValueError("Unknown workspace operation")
            elif target.path == "/palettes/cook" and not target.query:
                recipe = json.loads(self.body("application/json", 32 * 1024))
                self.download("palette.zip", BytesIO(build_palette_pack(root, recipe)))
            elif target.path == "/mix/subset" and not target.query:
                from .project.subset import ExcludedGroup, from_payload

                payload = self.body("application/json", 12 * 1024**2)
                with tempfile.TemporaryDirectory() as work:
                    name = "bof3-subset.zip"
                    try:
                        result = from_payload(root, payload, Path(work) / name)
                    except ExcludedGroup as error:
                        self.send_error(400, str(error))
                        return
                    with result.open("rb") as stream:
                        self.download(name, stream)
            elif target.path in ("/mix", "/character-pack") and not target.query:
                builder, name, limit = (
                    (build_mix, "bof3-mix.zip", 12)
                    if target.path == "/mix"
                    else (build_character_pack, "character.zip", 32)
                )
                recipe = json.loads(self.body("application/json", limit * 1024**2))
                # The builder copies if scratch and project are on different disks.
                with tempfile.TemporaryDirectory() as work:
                    result = builder(root, recipe, Path(work) / name)
                    with result.open("rb") as stream:
                        self.download(result.name, stream)
            else:
                _, route, edition, key = target.path.split("/")
                options = parse_qs(
                    target.query, strict_parsing=True, keep_blank_values=True
                )
                if route != "cook" or options.keys() - {"layer"}:
                    raise ValueError("Unknown request")
                (layer,) = options.get("layer", ["render"])
                data = (
                    self.body("application/json", 2 * MAX_PNG)
                    if layer == "bundle"
                    else self.body("image/png", MAX_PNG)
                )
                owner, result = build_edit(root, edition, key, data, layer)
                self.download(owner, BytesIO(result))
        except (BrokenPipeError, ConnectionResetError):
            self.close_connection = True
        except (ValueError, OSError, RuntimeError, BadZipFile, KeyError, TypeError):
            if self.path.startswith("/workspace/"):
                message = b"Check the selected method, bound keys, PNG dimensions and file size."
                self.send_response(400)
                self.send_header("Content-Type", "text/plain")
                self.send_header("Content-Length", str(len(message)))
                self.end_headers()
                self.wfile.write(message)
            else:
                self.send_error(400, "Unable to build pack")
        finally:
            COOK_SLOTS.release()

    def body(self, mime, limit):
        (size,) = self.headers.get_all("Content-Length", [])
        size = int(size)
        if (
            self.headers.get_content_type() != mime
            or self.headers.get("Transfer-Encoding")
            or not 0 < size <= limit
        ):
            raise ValueError("Invalid request body")
        self.connection.settimeout(30)
        data = self.rfile.read(size)
        if len(data) != size:
            raise ValueError("Truncated request body")
        return data

    def download(self, owner, stream, mime="application/zip"):
        size = stream.seek(0, 2)
        stream.seek(0)
        self.send_response(200)
        self.send_header("Content-Type", mime)
        self.send_header("Content-Disposition", f'attachment; filename="{owner}"')
        self.send_header("Content-Length", str(size))
        self.end_headers()
        shutil.copyfileobj(stream, self.wfile, length=512 * 1024)


def warm_editor(root):
    """Compress the public module once before a client requests the new build."""
    if not (root / WASM).is_file():
        return
    try:
        with BUNDLE_LOCK:
            stream, *_ = representation(root, WASM, True)
            stream.close()
    except (OSError, ValueError):
        # A concurrent publication may have replaced the module. Retry on demand.
        return


def tls_context(cert, key):
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.minimum_version = ssl.TLSVersion.TLSv1_2
    context.load_cert_chain(cert, key)
    return context


def local_certificate(root, hosts):
    """Create or reuse the self-signed certificate for LAN HTTPS listeners."""
    folder = root / ".studio/tls"
    cert, key, marker = folder / "cert.pem", folder / "key.pem", folder / "hosts"
    names = sorted(dict.fromkeys(hosts))
    manifest = "\n".join(names) + "\n"
    try:
        if (
            cert.is_file()
            and key.is_file()
            and marker.read_text(encoding="utf-8") == manifest
            and time.time() - cert.stat().st_mtime < 300 * 86400
        ):
            return cert, key
    except OSError:
        pass
    if folder.is_symlink():
        raise RuntimeError(f"Use a local TLS directory {folder}")
    folder.mkdir(mode=0o700, parents=True, exist_ok=True)

    def san_entry(host):
        try:
            ipaddress.ip_address(host)
        except ValueError:
            return f"DNS:{host}"
        return f"IP:{host}"

    san = ",".join(san_entry(host) for host in names)
    with tempfile.TemporaryDirectory(dir=folder) as work:
        stage = Path(work)
        new_cert, new_key = stage / "cert.pem", stage / "key.pem"
        command = [
            "openssl",
            "req",
            "-x509",
            "-newkey",
            "rsa:2048",
            "-nodes",
            "-sha256",
            "-days",
            "365",
            "-subj",
            "/CN=BOF3 Studio",
            "-addext",
            f"subjectAltName={san}",
            "-keyout",
            str(new_key),
            "-out",
            str(new_cert),
        ]
        try:
            result = subprocess.run(
                command, check=False, capture_output=True, text=True
            )
        except FileNotFoundError as error:
            raise RuntimeError(
                "Install openssl or pass --cert and --key to serve LAN HTTPS"
            ) from error
        if result.returncode:
            detail = result.stderr.strip().splitlines()
            raise RuntimeError(
                detail[-1] if detail else "Unable to create a TLS certificate"
            )
        new_key.chmod(0o600)
        new_cert.chmod(0o644)
        new_marker = stage / "hosts"
        new_marker.write_text(manifest, encoding="utf-8")
        new_key.replace(key)
        new_cert.replace(cert)
        new_marker.replace(marker)
    return cert, key


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=studio_root())
    parser.add_argument("--port", type=int, default=8787)
    parser.add_argument(
        "--bind",
        type=bind_address,
        action="append",
        help="Private IPv4 exposes downloadable assets to anyone on the trusted LAN",
    )
    parser.add_argument(
        "--lan",
        action="store_true",
        help="Also bind the detected private LAN IPv4 address over HTTPS",
    )
    parser.add_argument(
        "--cert",
        type=Path,
        help="Use this PEM certificate chain for HTTPS instead of a local self-signed one",
    )
    parser.add_argument(
        "--key",
        type=Path,
        help="Use this PEM private key with --cert for HTTPS",
    )
    parser.add_argument(
        "--watch",
        nargs="?",
        const="fast",
        choices=("fast", "optimized"),
        help="Rebuild and reload Rune after edits. Use optimized for performance measurements",
    )
    args = parser.parse_args(argv)
    if (args.cert is None) != (args.key is None):
        parser.error("Use --cert and --key together")
    if args.bind:
        hosts = list(dict.fromkeys(args.bind))
    elif args.lan:
        hosts = ["127.0.0.1"]
        lan = lan_address()
        if lan:
            hosts.append(lan)
        else:
            print(
                "No private LAN address found; serving loopback only.",
                file=sys.stderr,
            )
    else:
        hosts = ["127.0.0.1"]
    root = args.root.expanduser().resolve()
    stop = Event()
    try:
        if args.cert is not None:
            context = tls_context(args.cert.expanduser(), args.key.expanduser())
            secure_hosts = set(hosts)
        else:
            lan = [host for host in hosts if not ipaddress.ip_address(host).is_loopback]
            if lan:
                cert, key = local_certificate(root, lan)
                context = tls_context(cert, key)
                secure_hosts = set(lan)
            else:
                context, secure_hosts = None, set()
    except (OSError, RuntimeError) as error:
        parser.error(str(error))
    with ExitStack() as stack:
        servers = []
        for host in hosts:
            server = stack.enter_context(
                ThreadingHTTPServer((host, args.port), partial(Editor, directory=root))
            )
            if context is not None and host in secure_hosts:
                server.socket = context.wrap_socket(server.socket, server_side=True)
                server.tls = True
            servers.append(server)
        for server in servers:
            host, port = server.server_address[:2]
            scheme = "https" if getattr(server, "tls", False) else "http"
            print(f"{scheme}://{host}:{port}/", flush=True)
            Thread(target=server.serve_forever, daemon=True).start()
            stack.callback(server.shutdown)
        try:
            if args.watch:
                from . import watch

                profile = "web" if args.watch == "optimized" else "web-dev"
                watch.run(root, stop, profile, on_build=warm_editor)
            else:
                warm_editor(root)
                stop.wait()
        except KeyboardInterrupt:
            stop.set()


if __name__ == "__main__":
    main()
