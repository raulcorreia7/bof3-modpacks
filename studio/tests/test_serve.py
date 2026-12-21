"""Exercise the browser contract on a disposable loopback port and project."""

import argparse
import base64
import gzip
import hashlib
import json
import os
import shutil
import ssl
import tempfile
import tomllib
import unittest
from email.message import Message
from functools import partial
from http.client import HTTPConnection, HTTPSConnection
from http.server import ThreadingHTTPServer
from io import BytesIO
from pathlib import Path
from threading import Thread
from types import SimpleNamespace
from zipfile import ZipFile

from PIL import Image

from faithful import catalog
from pack_writer import write_pack

from ..serve import Editor, bind_address

KEY = "2x2-0123456789abcdef"


class Serve(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        server = ThreadingHTTPServer(
            ("127.0.0.1", 0), partial(Editor, directory=self.root)
        )
        self.addCleanup(server.server_close)
        self.address = server.server_address
        self.origin = f"http://{self.address[0]}:{self.address[1]}"
        thread = Thread(target=server.serve_forever, args=(0.02,))
        thread.start()
        self.addCleanup(thread.join)
        self.addCleanup(server.shutdown)

    def request(self, name, status=200, headers=None, data=None):
        client = HTTPConnection(*self.address, timeout=5)
        try:
            client.request(
                "GET" if data is None else "POST",
                "/" + name,
                headers=headers or {},
                body=data,
            )
            response = client.getresponse()
            self.assertEqual(response.status, status, name)
            return response.read()
        finally:
            client.close()

    def fixture(self, name, data="test"):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(data)

    def exchange(self, client, name, status=200, headers=None, method="GET", body=None):
        client.request(method, "/" + name, headers=headers or {}, body=body)
        response = client.getresponse()
        self.assertEqual(response.status, status, name)
        return response.headers, response.read()

    def test_old_bookmarks_route_to_the_installed_rune_editor(self):
        self.fixture("app/.rune-studio", "a" * 24)
        self.fixture("app/index.html", "Rune")
        client = HTTPConnection(*self.address, timeout=5)
        self.addCleanup(client.close)
        for link, target in [
            ("", "/app/"),
            ("index.html", "/app/"),
            ("audio/", "/app/#audio"),
            ("catalog/index.html", "/app/#catalog"),
            ("effects.html?spell=93", "/app/#effects?spell=93"),
            ("models.html", "/app/#models"),
        ]:
            with self.subTest(link=link):
                headers, _ = self.exchange(client, link, 307)
                self.assertEqual(headers["Location"], target)
        self.assertEqual(self.request("app/"), b"Rune")
        self.request("private/index.html", 404)

    def test_static_revalidation_and_connection_reuse(self):
        self.fixture("index.html", "home")
        client = HTTPConnection(*self.address, timeout=5)
        self.addCleanup(client.close)
        headers, body = self.exchange(client, "")
        self.assertEqual(body, b"home")
        self.assertEqual(headers["Cache-Control"], "private, no-cache")
        tag = headers["ETag"]
        self.assertRegex(tag, r'^"[^"]+"$')
        socket = client.sock
        self.assertIsNotNone(socket)
        for condition in (tag, "*", "W/" + tag, '"other", W/' + tag):
            for method in ("GET", "HEAD"):
                with self.subTest(condition=condition, method=method):
                    meta, data = self.exchange(
                        client, "index.html", 304, {"If-None-Match": condition}, method
                    )
                    self.assertEqual(data, b"")
                    self.assertNotIn("Content-Length", meta)
                    self.assertEqual(meta["ETag"], tag)
                    self.assertEqual(meta["Vary"], "Accept-Encoding")
                    self.assertEqual(meta["Cache-Control"], headers["Cache-Control"])
                    self.assertIs(client.sock, socket)

    def test_compact_gallery_indexes_are_public_and_revalidate(self):
        client = HTTPConnection(*self.address, timeout=5)
        self.addCleanup(client.close)
        accept = {"Accept-Encoding": "gzip"}
        for name in ("gallery-core.js", "gallery-characters.js"):
            self.fixture(name, "A" * 9999)
            first, data = self.exchange(client, name, headers=accept)
            self.assertEqual(gzip.decompress(data), b"A" * 9999)
            conditional = accept | {"If-None-Match": first["ETag"]}
            self.exchange(client, name, 304, conditional)
            self.fixture(name, "B" * 9999)
            changed, data = self.exchange(client, name, headers=conditional)
            self.assertNotEqual(first["ETag"], changed["ETag"])
            self.assertEqual(gzip.decompress(data), b"B" * 9999)
        self.fixture("gallery-other.js")
        self.exchange(client, "gallery-other.js", 404, conditional)

    def test_only_hashed_palette_scripts_are_public(self):
        key = "a4" * 32
        payload = "Z" * 10000
        name = f"palettes/records/{key}.js"
        self.fixture(name, payload)
        accept = {"Accept-Encoding": "gzip"}
        self.assertEqual(
            gzip.decompress(self.request(name, headers=accept)), payload.encode()
        )
        for wrong in (
            key + ".json",
            key[:-1] + ".js",
            key.upper() + ".js",
            "bindings.js",
        ):
            path = f"palettes/records/{wrong}"
            self.fixture(path, payload)
            self.request(path, 404, accept)

    def test_palette_json_requires_matching_content_and_public_metadata(self):
        for data, status in (
            ('{"words":[16,0,65535]}', 200),
            ('{"name":"/home/local"}', 404),
            ('{"id":"a","id":"b"}', 404),
        ):
            digest = hashlib.sha256(data.encode()).hexdigest()
            name = f"palettes/records/{digest}.json"
            self.fixture(name, data)
            self.request(name, status)
            self.fixture(name, "{}")
            self.request(name, 404)
        self.fixture("palettes/swatches.json", "{}")
        self.request("palettes/swatches.json")

    def test_media_replaced_between_ranges(self):
        name = "casts/clips/093.webm"
        path = self.root / name
        path.parent.mkdir(parents=True)
        data = bytes(range(256)) * 5000
        path.write_bytes(data)
        client = HTTPConnection(*self.address, timeout=5)
        self.addCleanup(client.close)
        headers, _ = self.exchange(client, name, method="HEAD")
        tag = headers["ETag"]
        seek = {"Range": "bytes=123-654321", "If-Range": tag}
        partial, body = self.exchange(client, name, 206, seek)
        self.assertEqual(partial["ETag"], tag)
        self.assertEqual(body, data[123:654322])
        self.assertEqual(partial["Content-Range"], f"bytes 123-654321/{len(data)}")
        self.exchange(client, name, 304, seek | {"If-None-Match": tag})
        for validator in ("W/" + tag, '"old"', "Fri, 02 Jan 1970 00:00:00 GMT"):
            full, body = self.exchange(
                client, name, headers=seek | {"If-Range": validator}
            )
            self.assertNotIn("Content-Range", full)
            self.assertEqual(body, data)
        revised = path.with_suffix(".new")
        revised.write_bytes(data[::-1])
        stamp = path.stat().st_mtime_ns
        os.utime(revised, ns=(stamp, stamp))
        revised.replace(path)
        full, body = self.exchange(client, name, headers=seek | {"If-None-Match": tag})
        self.assertNotEqual(full["ETag"], tag)
        self.assertEqual(body, data[::-1])
        self.assertNotIn("Content-Range", full)
        denied, _ = self.exchange(client, name, 416, {"Range": "bytes=9999999-"})
        self.assertEqual(denied["Cache-Control"], "no-store")
        self.assertNotIn("ETag", denied)

    def test_warmed_web_editor_matches_http_and_follows_publication(self):
        from ..serve import WASM, compressed_wasm, warm_editor

        client = HTTPConnection(*self.address, timeout=5)
        self.addCleanup(client.close)
        self.addCleanup(compressed_wasm.cache_clear)
        accept = {"Accept-Encoding": "gzip"}
        warm_editor(self.root)
        tag = None
        for revision in ["a", "b"]:
            self.fixture(WASM, revision * 20000)
            warm_editor(self.root)
            hits = compressed_wasm.cache_info().hits
            headers, data = self.exchange(client, WASM, headers=accept)
            self.assertEqual(compressed_wasm.cache_info().hits, hits + 1)
            self.assertEqual(gzip.decompress(data), revision.encode() * 20000)
            self.assertNotEqual(headers["ETag"], tag)
            tag = headers["ETag"]
        (self.root / WASM).unlink()
        self.fixture("private.wasm", "private" * 8000)
        (self.root / WASM).symlink_to(self.root / "private.wasm")
        warm_editor(self.root)
        self.exchange(client, WASM, 404, accept)

    def test_sanitized_and_gzip_validators(self):
        client = HTTPConnection(*self.address, timeout=5)
        self.addCleanup(client.close)
        name = "audio/metrics.json"
        payload = {"text": "x" * 10000}
        self.fixture(name, json.dumps(payload))
        headers, body = self.exchange(client, name)
        tag = headers["ETag"]
        self.assertEqual(json.loads(body), payload)
        accept = {"Accept-Encoding": "gzip"}
        encoded, compressed = self.exchange(
            client, name, headers=accept | {"If-None-Match": tag}
        )
        self.assertNotEqual(encoded["ETag"], tag)
        self.assertEqual(gzip.decompress(compressed), body)
        conditional = accept | {"If-None-Match": encoded["ETag"]}
        self.exchange(client, name, 304, conditional)
        partial, chunk = self.exchange(
            client, name, 206, conditional | {"Range": "bytes=10-20", "If-Range": tag}
        )
        self.assertEqual(chunk, body[10:21])
        self.assertNotIn("Content-Encoding", partial)
        self.fixture(
            name, json.dumps({"private": "/home/user/clip.wav", "text": "x" * 10000})
        )
        blocked, _ = self.exchange(client, name, 404, conditional)
        self.assertEqual(blocked["Cache-Control"], "no-store")
        self.assertNotIn("ETag", blocked)

    def test_cache_conditions_do_not_bypass_permissions_or_cache_writes(self):
        from unittest.mock import patch

        client = HTTPConnection(*self.address, timeout=5)
        self.addCleanup(client.close)
        self.fixture("gallery.js", "local")
        self.fixture("saves/card.mcr", "private")
        condition = {"If-None-Match": "*"}
        self.exchange(client, "gallery.js", 403, condition | {"Origin": "http://other"})
        self.exchange(client, "saves/card.mcr", 404, condition)
        self.exchange(client, "index.html", 404, condition)
        self.exchange(client, "gallery.js", 304, condition)
        with patch("studio.serve.build_palette_pack", return_value=b"palette"):
            headers, body = self.exchange(
                client,
                "palettes/cook",
                headers=condition
                | {"Origin": self.origin, "Content-Type": "application/json"},
                method="POST",
                body="{}",
            )
        self.assertEqual(body, b"palette")
        self.assertEqual(headers["Cache-Control"], "no-store")
        self.assertEqual(headers["Connection"], "close")
        self.assertNotIn("ETag", headers)

    def test_gzip_workflow_permission_revocation(self):
        client = HTTPConnection(*self.address, timeout=5)
        self.addCleanup(client.close)
        self.fixture("workflows/metrics.json", '{"sample":{}}')
        self.fixture("workflows/sample.json", json.dumps({"text": "x" * 9000}))
        accept = {"Accept-Encoding": "gzip"}
        headers, _ = self.exchange(client, "workflows/sample.json", headers=accept)
        self.fixture("workflows/metrics.json", "{}")
        self.exchange(
            client,
            "workflows/sample.json",
            404,
            accept | {"If-None-Match": headers["ETag"]},
        )

    def test_bind(self):
        for value in ("127.0.0.1", "192.168.100.30", "172.16.0.10", "10.1.1.1"):
            self.assertEqual(bind_address(value), value)
        for value in ("0.0.0.0", "203.0.113.1", "::", "localhost", "172.32.0.1"):
            with self.assertRaises(argparse.ArgumentTypeError):
                bind_address(value)

    def test_media_seek(self):
        name = "casts/clips/revamp/093.webm"
        self.fixture(name, "abcdefghij")
        for header, expected, data in (
            ("bytes=4-6", "bytes 4-6/10", b"efg"),
            ("bytes=7-", "bytes 7-9/10", b"hij"),
            ("bytes=-2", "bytes 8-9/10", b"ij"),
            ("bytes=9-20", "bytes 9-9/10", b"j"),
        ):
            for method in ("GET", "HEAD"):
                client = HTTPConnection(*self.address, timeout=5)
                try:
                    client.request(method, "/" + name, headers={"Range": header})
                    response = client.getresponse()
                    self.assertEqual(response.status, 206)
                    self.assertEqual(response.getheader("Accept-Ranges"), "bytes")
                    self.assertEqual(response.getheader("Content-Range"), expected)
                    self.assertEqual(
                        response.getheader("Content-Length"), str(len(data))
                    )
                    self.assertEqual(response.read(), data if method == "GET" else b"")
                finally:
                    client.close()
        for spec in ("-", "-0", "1-0", "0-2,4-6", "10-", "z", "1" * 100 + "-"):
            self.request(name, 416, headers={"Range": "bytes=" + spec})
        self.request(
            "casts/clips/../../../saves/slot.webm", 404, headers={"Range": "bytes=0-1"}
        )

    def test_specialized_cooks_enforce_origin_and_mime(self):
        from unittest.mock import patch

        headers = {"Content-Type": "application/json", "Origin": self.origin}
        for route in ("palettes/cook", "character-pack"):
            self.request(route, 403, data="{}")
            self.request(route, 400, headers={"Origin": self.origin}, data="{}")
            self.request(route + "?file=abc", 400, headers=headers, data="{}")
        with patch("studio.serve.build_palette_pack", return_value=b"palette") as build:
            response = self.request(
                "palettes/cook", headers=headers, data='{"id":"test"}'
            )
            self.assertEqual(response, b"palette")
            build.assert_called_once_with(self.root, {"id": "test"})

        def pack(root, recipe, output):
            self.assertEqual(root, self.root)
            self.assertEqual(recipe, {"version": 1})
            output.write_bytes(b"character")
            return output

        with patch("studio.serve.build_character_pack", side_effect=pack):
            self.assertEqual(
                self.request("character-pack", headers=headers, data='{"version":1}'),
                b"character",
            )

    def test_game_data_compiles_real_download_without_mutating_sources(self):
        from .test_game_data import fixture, herb, recipe

        fixture(self.root)

        def snapshot():
            return {
                p.relative_to(self.root): p.read_bytes()
                for p in self.root.rglob("*")
                if p.is_file()
            }

        before = snapshot()
        draft = recipe(
            herb(75), {"table": "enemies", "area": 24, "id": 7, "fields": {"hp": 54}}
        )
        client = HTTPConnection(*self.address, timeout=5)
        self.addCleanup(client.close)
        headers, data = self.exchange(
            client,
            "api/game-data",
            method="POST",
            headers={
                "Origin": self.origin,
                "Content-Type": "application/json; charset=utf-8",
                "If-None-Match": "*",
                "Accept-Encoding": "gzip",
            },
            body=json.dumps(draft, ensure_ascii=False).encode(),
        )
        self.assertEqual(headers["Cache-Control"], "no-store")
        self.assertNotIn("ETag", headers)
        self.assertNotIn("Content-Encoding", headers)
        self.assertEqual(headers["Content-Type"], "application/zip")
        self.assertEqual(
            headers["Content-Disposition"], 'attachment; filename="game-data.pk4"'
        )
        self.assertEqual(int(headers["Content-Length"]), len(data))
        with ZipFile(BytesIO(data)) as archive:
            self.assertIsNone(archive.testzip())
            manifest = tomllib.loads(archive.read("mod.toml").decode())
            self.assertEqual(
                (manifest["id"], manifest["name"]), (draft["id"], draft["name"])
            )
            self.assertEqual(manifest["capabilities"], ["data.write"])
            self.assertIn(
                b'data.patch("items",3,{price=75})', archive.read("scripts/data.luau")
            )
            self.assertIn(
                b'if area==24 then\ndata.patch("enemies",7,{hp=54})',
                archive.read("scripts/control.luau"),
            )
        self.assertEqual(snapshot(), before)

    def test_game_data_rejects_malformed_and_ambiguous_recipes(self):
        from .test_game_data import fixture, herb, recipe

        fixture(self.root)
        valid = json.dumps(recipe(herb()))
        headers = {"Origin": self.origin, "Content-Type": "application/json"}
        for case, body in {
            "invalid utf8": b"\xff",
            "truncated": valid[:-1],
            "non-object": "[]",
            "empty changes": json.dumps(recipe()),
            "invalid slug": json.dumps(recipe(herb()) | {"id": "../save"}),
            "duplicate metadata": valid.replace(
                '"version": 1', '"version": 2,"version": 1'
            ),
            "duplicate nested key": valid.replace(
                '"price": 50', '"price": 40,"price": 50'
            ),
            "duplicate row": json.dumps(recipe(herb(), herb(75))),
            "wrong type": json.dumps(recipe(herb(True))),
            "out of range": json.dumps(recipe(herb(-1))),
            "unchanged": json.dumps(recipe(herb(5))),
        }.items():
            with self.subTest(case=case):
                response = self.request("api/game-data", 400, headers, body)
                self.assertNotIn(str(self.root).encode(), response)
        self.assertTrue(
            self.request("api/game-data", headers=headers, data=valid).startswith(b"PK")
        )

    def test_game_data_limits_and_offline_origin(self):
        from unittest.mock import patch

        from .test_game_data import herb, recipe

        name = "api/game-data"
        valid = json.dumps(recipe(herb()))
        headers = {"Origin": self.origin, "Content-Type": "application/json"}
        with patch("studio.project.game_data.cook") as compiler:
            self.request(name, 404)
            self.request(name + "?project=other", 400, headers, valid)
            for origin in (None, "null", "file://", "http://other"):
                request_headers = {"Content-Type": "application/json"}
                if origin is not None:
                    request_headers["Origin"] = origin
                self.request(name, 403, request_headers, valid)
            for opts in (
                {"Content-Type": "text/plain"},
                {"Content-Length": "0"},
                {"Content-Length": str(2 * 1024**2 + 1)},
                {"Transfer-Encoding": "chunked"},
            ):
                # Send only the small recipe. A declared oversize must fail before reading.
                with self.subTest(headers=opts):
                    self.request(name, 400, headers | opts, valid)
            compiler.assert_not_called()

    def test_private_lan_game_data_requires_matching_origin(self):
        # Exercise the handler's LAN checks without binding an external interface.
        host = "192.168.9.4"
        address = f"{host}:8787"

        def allowed(client, origin=None, tls=False):
            headers = Message()
            headers["Host"] = address
            if origin is not None:
                headers["Origin"] = origin
            request = SimpleNamespace(
                command="POST",
                client_address=(client, 50001),
                server=SimpleNamespace(server_address=(host, 8787), tls=tls),
                headers=headers,
            )
            return Editor.allowed(request)

        self.assertFalse(allowed("192.168.9.8"))
        self.assertTrue(allowed("192.168.9.8", "http://" + address))
        self.assertFalse(allowed("192.168.9.8", "http://" + address, tls=True))
        self.assertTrue(allowed("192.168.9.8", "https://" + address, tls=True))
        self.assertFalse(allowed("203.0.113.1", "http://" + address))
        self.assertFalse(allowed("203.0.113.1", "https://" + address, tls=True))

    @unittest.skipUnless(shutil.which("openssl"), "openssl is required for local TLS")
    def test_local_certificate_serves_https(self):
        from ..serve import local_certificate, tls_context

        cert, key = local_certificate(self.root, ["192.168.9.4"])
        self.assertEqual(local_certificate(self.root, ["192.168.9.4"]), (cert, key))
        self.assertEqual(key.stat().st_mode & 0o777, 0o600)
        self.fixture("index.html", "secure")
        server = ThreadingHTTPServer(
            ("127.0.0.1", 0), partial(Editor, directory=self.root)
        )
        self.addCleanup(server.server_close)
        server.socket = tls_context(cert, key).wrap_socket(
            server.socket, server_side=True
        )
        server.tls = True
        thread = Thread(target=server.serve_forever, args=(0.02,))
        thread.start()
        self.addCleanup(thread.join)
        self.addCleanup(server.shutdown)
        context = ssl.create_default_context()
        context.check_hostname = False
        context.verify_mode = ssl.CERT_NONE
        client = HTTPSConnection(
            "127.0.0.1", server.server_address[1], timeout=5, context=context
        )
        self.addCleanup(client.close)
        client.request("GET", "/index.html")
        response = client.getresponse()
        self.assertEqual(response.status, 200)
        self.assertEqual(response.read(), b"secure")

    def test_dialogue_data_items_and_thumbnail_routes(self):
        for name in (
            "dialogue.html",
            "dialogue.js",
            "dialogue.css",
            "dialogue/index.js",
            "data.html",
            "data.js",
            "data.css",
            "data/index.js",
            "items/index.html",
            "items/items.js",
            "items/items.css",
            "items/index.js",
            "items/original/0/1.png",
            "items/faithful/3/51.png",
            "items/media/items/3/51.png",
            "items/source/guards.svg",
            "items/faithful-items.pk4",
            "items/illustrated-items.pk4",
            "items/contact.png",
            "casts/thumbs/093.webp",
        ):
            self.fixture(name)
            with self.subTest(name=name):
                self.assertEqual(self.request(name), b"test")
        self.assertEqual(self.request("items/"), b"test")
        self.fixture("items/index.json", '{"items":[]}')
        self.assertEqual(json.loads(self.request("items/index.json")), {"items": []})
        for name in (
            "dialogue/index.json",
            "data/index.json",
            "dialogue/private.js",
            "data/edits.json",
            "items/source/private.js",
            "items/custom.pk4",
            "items/preview/9/51.png",
            "casts/thumbs/93.webp",
            "casts/thumbs/093.png",
            "casts/thumbs/private.webp",
        ):
            self.fixture(name)
            with self.subTest(name=name):
                self.request(name, 404)
        (self.root / "casts/thumbs/094.webp").symlink_to(self.root / "data/index.json")
        self.request("casts/thumbs/094.webp", 404)

    def test_public_views(self):
        for name in (
            "index.html",
            "editor.html",
            "models.html",
            "models.LICENSE.txt",
            "models.js",
            "effects.js",
            "casts/images/003.png",
            "spells/textures/" + ("e" * 64) + "/palette-00.png",
            "spells/draws.js",
            "palettes/spells.js",
            "work/t2-prepared/audio/banks/magic01/samples/vag001.wav",
            "demo.html",
            "toggles.html",
            "toggles/images/" + ("f" * 64) + ".png",
            "scenes/studio/maps.png",
            "items/preview/3/51.png",
            "sprite-editions/contours/hero-s7/0001.png",
            "scenes/field4x/area075/modern.png",
            "viewer.js",
            "audio/music/warmth.wav",
            "workflows/party.png",
            "scenes/field4x/area075/hd.png",
            "scenes/field4x/area075/plain.png",
            "scenes/icons/a-44.png",
            f"scenes/icons/{KEY}.png",
            f"brightmaps/faithful-party-01/{KEY}.png",
            f"editions/hd/upscaled/hd-party-01/{KEY}.png",
            "work/t2-prepared/sprites/bank/s1_frames/0000.png",
        ):
            self.fixture(name)
            self.assertEqual(self.request(name), b"test")
        self.request("")
        self.request("editor.html", headers={"Host": f"localhost:{self.address[1]}"})
        self.request("editor.html", 403, headers={"Host": "localhost"})
        self.request("editor.html", 403, headers={"Origin": "http://localhost"})

    def test_draw_and_palette_indexes_follow_public_metadata_rules(self):
        for path in ("spells/draws.json", "palettes/spells.json"):
            self.fixture(path, '{"textures": ["one", "two"]}')
            self.assertEqual(
                json.loads(self.request(path)), {"textures": ["one", "two"]}
            )
            self.fixture(path, '{"source":"/home/user/clip.wav"}')
            self.request(path, 404)

    def test_downloads_only_indexed_comfy_samples(self):
        metrics = {"bicubic": {"menus": [KEY + ".png", 0.1]}}
        self.fixture("workflows/metrics.json", json.dumps(metrics))
        for path, status in (
            ("workflows/bicubic/menus.comfy.zip", 200),
            ("workflows/bicubic/party.comfy.zip", 404),
            ("workflows/other/menus.comfy.zip", 404),
            ("workflows/bicubic/menus.zip", 404),
        ):
            self.fixture(path)
            self.request(path, status)

    def test_private_artifacts(self):
        for name in (
            "sources.json",
            "work/t1-extracted/disc/SLUS_004.22",
            "work/t2-prepared/prepared.json",
            "edits/art.png",
            "saves/card.mcr",
            "integration/native.json",
        ):
            self.fixture(name)
            self.request(name, 404)
        self.request("edits/", 404)
        (self.root / "editor.html").symlink_to(self.root / "saves/card.mcr")
        self.request("editor.html", 404)
        self.fixture("audio/metrics.json", '{"source":"/home/user/clip.wav"}')
        self.request("audio/metrics.json", 404)

    def test_public_catalog(self):
        self.fixture("work/t2-prepared/meshes/world00_area001.glb")
        self.fixture(
            "catalog/inventory.csv",
            "stage,group,section,asset,source,slot,format,path,bytes\n"
            "Disc,original,x,raw,,,EMI,work/t1-extracted/disc/secret.EMI,16\n"
            "Prepared,map,x,world,,,glb,work/t2-prepared/meshes/world00_area001.glb,32\n"
            "Prepared,map,x,world,,,glb,work/t2-prepared/meshes/world00_area002.glb,32\n",
        )
        for file in ("files.js", "inventory.csv"):
            response = self.request("catalog/" + file)
            self.assertNotIn(b"secret", response)
            self.assertIn(b"area001.glb", response)
            self.assertNotIn(b"area002.glb", response)

    def test_catalog_filters_linked_parents_and_files(self):
        target = self.root / "work/t2-prepared/meshes"
        self.fixture("private/world00_area001.glb")
        self.fixture(
            "catalog/inventory.csv",
            "stage,group,section,asset,source,slot,format,path,bytes\n"
            "Prepared,map,x,world,,,glb,work/t2-prepared/meshes/world00_area001.glb,32\n",
        )
        target.parent.mkdir(parents=True, exist_ok=True)
        target.symlink_to(self.root / "private", target_is_directory=True)
        self.assertNotIn(b"area001.glb", self.request("catalog/inventory.csv"))
        target.unlink()
        target.mkdir()
        (target / "world00_area001.glb").symlink_to(
            self.root / "private/world00_area001.glb"
        )
        self.assertNotIn(b"area001.glb", self.request("catalog/files.js"))

    def test_font_search_and_pack_index_survive_path_validation(self):
        from ..app_catalog import publish
        from ..project import bindings, navigation
        from ..project.indexes import publish_catalog

        records = [{"key": KEY, "shape": [["ascii", "/", 0]]}]
        data = bindings.compile_sets(bindings.lettering(records), {KEY})
        publish_catalog(self.root / "bindings", data)
        navigation.publish(self.root, navigation.inventory(self.root))
        publish(self.root, self.root / "app/catalog")
        hits = json.loads(self.request("studio-index.json"))
        self.assertEqual(hits[0][:2], ["Slash / · Ascii", "play?set=letter:ascii-2f"])
        self.assertEqual(
            json.loads(self.request("app/catalog/bindings/index.json")), data
        )
        self.fixture(
            "studio-index.json",
            '[["/home/user/private","audio?wav=foo","Audio","name"]]',
        )
        self.request("studio-index.json", 404)
        self.request("studio-keys.json", 404)

    def test_json_is_byte_exact_and_rejects_duplicate_fields(self):
        name = "audio/metrics.json"
        payload = '{"song": "track 1", "index": [1,2]}\n'
        self.fixture(name, payload)
        self.assertEqual(self.request(name), payload.encode())
        self.fixture(name, '{"path": "/home/user/private", "path": "ok"}')
        self.request(name, 404)

    def test_image_preview_batches_are_exact_bounded_and_public_only(self):
        path = f"originals/faithful-party-01/{KEY}.png"
        other = f"editions/revamp/upscaled/revamp-party-01/{KEY}.png"
        files = [path, other]
        self.fixture(path, "raw")
        self.fixture(other, "processed")
        batch = "preview/images.zip?p=" + "&p=".join(files)
        data = self.request(batch)
        self.assertEqual(self.request(batch), data)
        with ZipFile(BytesIO(data)) as archive:
            self.assertEqual(archive.namelist(), files)
            for name in files:
                self.assertEqual(archive.read(name), self.request(name))
        self.assertEqual(
            self.request(batch, headers={"Range": "bytes=2-6"}, status=206), data[2:7]
        )
        (self.root / other).unlink()
        with ZipFile(BytesIO(self.request(batch))) as archive:
            self.assertEqual(archive.namelist(), [path])
        (self.root / other).symlink_to(self.root / path)
        self.request(batch, 404)
        for invalid in (
            "p=",
            "p=../" + path,
            "p=" + path,
            "a=b",
            "p=/tmp/file.png",
            "p=private.png",
            "p=app/catalog/files.json",
            "p=gallery.js",
            "&".join("p=" + str(i) for i in range(64)),
        ):
            self.request(f"preview/images.zip?p={path}&{invalid}", 404)
        with (self.root / path).open("wb") as file:
            file.truncate(8 * 1024**2 + 1)
        self.request(f"preview/images.zip?p={path}", 404)

    def test_compression_invalidation_and_ranges(self):
        first = "a" * 9999
        self.fixture("gallery.js", first)
        accept = {"Accept-Encoding": "br, gzip"}
        self.assertEqual(
            gzip.decompress(self.request("gallery.js", headers=accept)), first.encode()
        )
        second = "b" * len(first)
        self.fixture("new.js", second)
        (self.root / "new.js").replace(self.root / "gallery.js")
        for header in ("gzip;q=0", "gzip;q=bad", "br"):
            self.assertEqual(
                self.request("gallery.js", headers={"Accept-Encoding": header}),
                second.encode(),
            )
        self.assertEqual(
            self.request("gallery.js", 206, accept | {"Range": "bytes=2-3"}), b"bb"
        )
        client = HTTPConnection(*self.address, timeout=5)
        try:
            client.request("GET", "/gallery.js", headers=accept)
            response = client.getresponse()
            self.assertEqual(response.getheader("Vary"), "Accept-Encoding")
            self.assertEqual(response.getheader("Content-Encoding"), "gzip")
            self.assertEqual(gzip.decompress(response.read()), second.encode())
        finally:
            client.close()
        self.fixture("studio.svg", "<svg/>")
        self.assertEqual(self.request("favicon.ico"), b"<svg/>")
        self.fixture("projects/studio/index.sqlite", first)
        self.request("projects/studio/index.sqlite", 404, headers=accept)

    def test_local_project_processing_and_pack_export(self):
        from .test_mix import A, entries, png

        packs = self.root / "editions/revamp/packs"
        packs.mkdir(parents=True)
        owner = "revamp-party-01"
        write_pack(packs / (owner + ".pk4"), entries(owner, [A], "red"))
        catalog(packs, "revamp")
        raw = png("RGBA", (2, 1), "blue")
        headers = {"Content-Type": "image/png", "Origin": self.origin}
        url = "workspace/process?method=revamp"
        self.request(url, 403, data=raw)
        for body in (b"bad", png("RGB", (1025, 1), "blue")):
            self.request(url, 400, headers, body)
        for suffix in ("&unrecognized=0", "&method=revamp", "-unknown"):
            self.request(url + suffix, 400, headers, raw)
        art = self.request(url, headers=headers, data=raw)
        with Image.open(BytesIO(art)) as image:
            self.assertEqual(image.size, (8, 4))
        recipe = {
            "version": 1,
            "items": [{"key": A, "png": base64.b64encode(art).decode()}],
        }
        endpoint = "workspace/export?edition=revamp"
        headers["Content-Type"] = "application/json"
        payload = self.request(endpoint, headers=headers, data=json.dumps(recipe))
        with (
            ZipFile(BytesIO(payload)) as bundle,
            ZipFile(BytesIO(bundle.read("mods/" + owner + ".pk4"))) as archive,
            Image.open(BytesIO(archive.read("media/render/" + A + ".png"))) as image,
        ):
            self.assertEqual(image.getpixel((0, 0)), (0, 0, 255))
        for invalid in (
            recipe | {"items": recipe["items"] * 2},
            recipe | {"items": [{"key": A, "png": "!"}]},
            recipe | {"version": True},
            [],
            {},
        ):
            self.request(endpoint, 400, headers, json.dumps(invalid))
        self.assertFalse((self.root / "projects").exists())

    def test_cook(self):
        packs = self.root / "editions/faithful/packs"
        packs.mkdir(parents=True)
        pack = packs / "faithful-party-01.pk4"
        member = f"media/render/{KEY}.png"
        write_pack(pack, {"mod.toml": b"textures = true", member: b"old"})
        catalog(packs)
        path = f"cook/faithful/{KEY}"
        png = BytesIO()
        Image.new("RGB", (8, 8), "blue").save(png, "PNG")
        body = png.getvalue()
        headers = {"Content-Type": "image/png", "Origin": self.origin}
        self.request(path, 403, data=body)
        self.request(
            path, 403, headers=headers | {"Origin": "http://localhost"}, data=body
        )
        response = self.request(path, headers=headers, data=body)
        with (
            ZipFile(BytesIO(response)) as archive,
            Image.open(BytesIO(archive.read(member))) as image,
        ):
            self.assertEqual(image.getpixel((0, 0)), (0, 0, 255))
        with ZipFile(pack) as archive:
            self.assertEqual(archive.read(member), b"old")

        payload = {"render": base64.b64encode(body).decode()}
        for layer, dim in (("coverage", 8), ("brightmaps", 2)):
            mask = BytesIO()
            Image.new("L", (dim, dim), 114).save(mask, "PNG")
            payload[layer] = base64.b64encode(mask.getvalue()).decode()
        headers["Content-Type"] = "application/json"
        path += "?layer=bundle"
        cooked = self.request(path, headers=headers, data=json.dumps(payload))
        with ZipFile(BytesIO(cooked)) as archive:
            for layer in payload:
                with Image.open(
                    BytesIO(archive.read(f"media/{layer}/{KEY}.png"))
                ) as image:
                    self.assertEqual(
                        image.getpixel((0, 0)),
                        (0, 0, 255) if layer == "render" else 114,
                    )
        for invalid in [
            [],
            {},
            {"render": "*"},
            {"../bad": payload["render"]},
            {"brightmaps": payload["coverage"]},
        ]:
            self.request(path, 400, headers, json.dumps(invalid))
        with ZipFile(pack) as archive:
            self.assertEqual(archive.read(member), b"old")

    def test_mix(self):
        from .test_mix import A, entries

        packs = self.root / "editions/revamp/packs"
        packs.mkdir(parents=True)
        for part, keys in [("party-01", [A]), ("balanced", [])]:
            name = f"revamp-{part}"
            write_pack(packs / (name + ".pk4"), entries(name, keys, "red"))
        catalog(packs, "revamp")
        route = "mix"
        headers = {"Content-Type": "application/json", "Origin": self.origin}
        recipe = {
            "edition": "revamp",
            "version": 1,
            "profile": "balanced",
            "groups": ["party"],
        }
        self.request(route, 403, data=json.dumps(recipe))
        self.request(route, 400, headers, json.dumps(recipe | {"groups": ["../saves"]}))
        response = self.request(route, headers=headers, data=json.dumps(recipe))
        with ZipFile(BytesIO(response)) as archive:
            self.assertEqual(json.loads(archive.read("recipe.json")), recipe)
            for part in ["balanced", "party-01"]:
                name = f"revamp-{part}.pk4"
                self.assertEqual(
                    archive.read("mods/" + name), (packs / name).read_bytes()
                )
        self.assertEqual(list(self.root.iterdir()), [self.root / "editions"])

    def test_exact_mix_subset(self):
        from .test_subset import ACTOR, RECIPE, fixture

        fixture(self.root)
        self.fixture("bindings/index.js")
        self.request("bindings/index.js")
        self.request("bindings/index.json", 404)
        path = "mix/subset"
        headers = {"Origin": self.origin, "Content-Type": "application/json"}
        payload = {"id": ACTOR, "recipe": RECIPE}
        body = json.dumps(payload)
        self.request(path, 403, data=body)
        self.request(
            path, 400, headers | {"Content-Length": str(12 * 1024**2 + 1)}, body
        )
        self.request(path, 400, headers | {"Content-Type": "text/plain"}, body)
        for invalid in (
            "[]",
            body.replace("{", '{"id":"other",', 1),
            json.dumps(payload | {"path": "private"}),
            json.dumps(payload | {"id": "actor:ryu"}),
        ):
            self.request(path, 400, headers, invalid)
        disabled = payload | {"recipe": RECIPE | {"groups": ["portraits"]}}
        self.assertIn(
            b"include all groups used by this set",
            self.request(path, 400, headers, json.dumps(disabled)),
        )
        client = HTTPConnection(*self.address, timeout=5)
        self.addCleanup(client.close)
        meta, data = self.exchange(
            client, path, headers=headers, method="POST", body=body
        )
        self.assertEqual(meta["Content-Type"], "application/zip")
        self.assertIn("bof3-subset.zip", meta["Content-Disposition"])
        self.assertIn("no-store", meta["Cache-Control"])
        with ZipFile(BytesIO(data)) as archive:
            self.assertEqual(json.loads(archive.read("selection.json"))["id"], ACTOR)
