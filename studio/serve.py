"""Serve the editor on loopback and cook the owning PK4 without writing to the project."""

import argparse
import json
import shutil
import tempfile
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import urlsplit

from .styles import EDITIONS, edition_root
from .textures import cook, dimensions


def build_edit(root, edition, key, data):
    if edition not in EDITIONS:
        raise ValueError("Invalid edition")
    dimensions(key)
    packs = edition_root(root, edition) / "packs"
    records = json.loads((packs / "catalog.json").read_text())["packs"]
    owner = next((r["file"] for r in records if key in r["textures"]), None)
    if not owner or Path(owner).name != owner or not owner.startswith(edition + "-"):
        raise ValueError("Unknown render key")
    with tempfile.TemporaryDirectory() as work:
        base = Path(work) / "base"
        base.mkdir()
        shutil.copyfile(packs / owner, base / owner)
        (Path(work) / f"{key}.png").write_bytes(data)
        result = Path(work) / "result"
        cook(base, Path(work), result, optimize=True)
        return owner, (result / owner).read_bytes()


class Editor(SimpleHTTPRequestHandler):
    def allowed(self):
        host = f"127.0.0.1:{self.server.server_port}"
        return (
            self.headers.get("Host") == host
            and self.headers.get("Origin", f"http://{host}") == f"http://{host}"
        )

    def send_head(self):
        root = Path(self.directory).resolve()
        target = Path(self.translate_path(self.path)).resolve()
        if (
            not self.allowed()
            or not target.is_relative_to(root)
            or any(
                part.startswith(".") or part == "integration"
                for part in target.relative_to(root).parts
            )
        ):
            self.send_error(403)
            return None
        return super().send_head()

    def do_POST(self):
        if not self.allowed():
            self.send_error(403)
            return
        try:
            _, route, edition, key = urlsplit(self.path).path.split("/")
            size = int(self.headers.get("Content-Length", "0"))
            if route != "cook" or not 0 < size <= 16 * 1024**2:
                raise ValueError("Expected a single PNG up to 16 MiB")
            owner, data = build_edit(
                Path(self.directory), edition, key, self.rfile.read(size)
            )
        except (ValueError, OSError) as exc:
            self.send_error(400, str(exc))
            return
        self.send_response(200)
        self.send_header("Content-Type", "application/zip")
        self.send_header("Content-Disposition", f'attachment; filename="{owner}"')
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=Path.home() / "bof3-studio")
    parser.add_argument("--port", type=int, default=8787)
    args = parser.parse_args()
    with ThreadingHTTPServer(
        ("127.0.0.1", args.port), partial(Editor, directory=args.root)
    ) as server:
        print(f"http://127.0.0.1:{server.server_port}/editor.html", flush=True)
        server.serve_forever()


if __name__ == "__main__":
    main()
