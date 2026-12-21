"""Generate private, editable battle layers from verified direct cast replays.

Run python -m studio draw_stream ROOT OUTPUT --casts build/validation/direct-casts/casts
after studio.rendering.spell_draws. OUTPUT must be fresh. Place the resulting tree at
ROOT/draw-stream for Studio. This reads draw packets and the original SPU
mix. It needs no recorded video and neither modifies nor installs Enhanced.

Use the Linux Ninja build with compile_commands.json and the flac encoder,
or pass --no-audio. These layers isolate actors and effects from the HUD
and scenery. Transient VRAM reads use lossless texture sheets. A partial
cast reports unresolved triangles. UVs are native and texture-local.
The clip has exclusive right and
bottom edges. STP and compact particle data use URL-safe base64.
"""

import argparse
import base64
import hashlib
import json
import os
import struct
import subprocess
import tempfile
import wave
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
from PIL import Image

from faithful import capture_info
from texture_pack import capture_key

from .. import paths
from . import clips, spell_draws, spell_survey
from .fields import digest
from .sampled_pages import Pages

# See draw_stream.inc. Header fields are tick, tpage, CLUT, semi/sample bits, texture
# rectangle, display clip, runtime pixel hash and PSX texture window.
HEADER = struct.Struct("<12HQI")
VERTEX = struct.Struct("<4h3Bx")
WORDS = (HEADER.size + 3 * VERTEX.size) // 2
FLAT = 0x8000
POLYGON = 0x2000
SPRITE = 0x0400
FLIP_U = 0x0800
TILE_SEAM = 0x0200
FULL = [0, 0, 320, 240]


def encoded(data):
    return base64.urlsafe_b64encode(data).decode("ascii")


def write(path, data):
    path.write_text(json.dumps(data, separators=(",", ":"), allow_nan=False) + "\n")


def audio_track(wav, path, ticks, total):
    """Use the same sample-exact boundaries as clips, before video encoding."""
    with wave.open(str(wav)) as audio:
        if (
            audio.getparams()[:4] != (2, 2, 44100, clips.samples(total))
            or total < ticks.stop
        ):
            raise ValueError("Unexpected SPU recording length or format")
        start = clips.samples(ticks.start)
        count = clips.samples(ticks.stop) - start
        audio.setpos(start)
        pcm = audio.readframes(count)
    if len(pcm) != 4 * count:
        raise ValueError("Incomplete SPU recording")
    subprocess.run(
        [
            "flac",
            "--silent",
            "--force-raw-format",
            "--endian=little",
            "--sign=signed",
            "--channels=2",
            "--bps=16",
            "--sample-rate=44100",
            f"--input-size={len(pcm)}",
            "--verify",
            "-o",
            path,
            "-",
        ],
        input=pcm,
        check=True,
    )
    return hashlib.sha256(pcm).hexdigest()


def preview_png(raw, size, path):
    # STP controls blending. Coverage follows the complete PSX word, so
    # a black STP pixel survives and non-black STP-clear pixels stay visible.
    image = Image.frombytes("RGBA", size, raw)
    coverage = (np.frombuffer(raw, "<u4") != 0).astype("u1") * 255
    image.putalpha(Image.frombytes("L", size, coverage.tobytes()))
    image.save(path, compress_level=2)


class Textures:
    """Bind each sampled rectangle to its verified render key, never by UV alone."""

    def __init__(self, root, output, folder, catalog, refs):
        self.root = root
        self.output = output
        self.folder = folder
        self.catalog = catalog
        self.refs = refs
        self.entries = []
        self.indices = {}
        self.pages = Pages()

    def add(self, header):
        _, flags, clut, state, u, v, w, h, *_, pixel_hash, _ = header
        key = f"{w}x{h}-{pixel_hash:016x}"
        page = flags & 0x19F
        if state & 2:
            return self.pages.add(
                page, clut, key, (u, v, w, h), self.folder / f"{key}.bin"
            )
        identity = (key, page, clut, u, v)
        if identity in self.indices:
            return self.indices[identity]
        capture = self.folder / "dump" / f"{key}.bin"
        raw = capture.read_bytes()
        if len(raw) != w * h * 4:
            raise ValueError(f"Incomplete draw capture {key}")
        original = self.catalog.get(key)
        if original:
            pack = original["pack"]
            source = f"originals/{pack}/{key}.png"
            if not (self.root / source).is_file():
                raise ValueError(f"Source mismatch for {key}")
        else:
            # Effect-tinted actors can have a temporary CLUT never seen in
            # the installed packs. Keep these out of the user's originals.
            capture_info(capture)
            pack = ""
            source = self.write_sample(key, raw, w, h)
        index = len(self.entries)
        self.indices[identity] = index
        self.record(
            key, raw, (u, v, w, h), page, clut, source, pack, self.refs.get(key, {})
        )
        return index

    def write_sample(self, key, raw, w, h):
        dest = self.output / "textures" / f"{key}.png"
        if not dest.exists():
            local = self.folder / f"{key}.png"
            preview_png(raw, (w, h), local)
            try:
                os.link(local, dest)
            except FileExistsError:
                pass  # Another cast published the same verified pixels.
        return f"draw-stream/textures/{key}.png"

    def publish_page(self, page, clut, sheet):
        h, w = sheet.pixels.shape
        raw = sheet.pixels.tobytes()
        key = capture_key(w, h, raw)
        source = self.write_sample(key, raw, w, h)
        self.record(key, raw, (0, 0, w, h), page, clut, source, "", {})
        self.entries[-1]["samples"] = sheet.regions
        return len(self.entries) - 1

    def record(self, key, raw, box, page, clut, source, pack, ref):
        u, v, w, h = box
        stamp = hashlib.sha256(raw).hexdigest()
        if pack and stamp != self.catalog[key]["source_sha256"]:
            raise ValueError(f"Source mismatch for {key}")
        stp = np.packbits(np.frombuffer(raw, "u1")[3::4] == 255, bitorder="little")
        self.entries.append(
            {
                "key": key,
                "width": w,
                "height": h,
                "source": source,
                "pack": pack,
                "stamp": stamp,
                "stp": encoded(stp),
                "page": [(page & 15) * 64, (page & 16) * 16],
                "origin": [u, v],
                "bpp": min((page >> 7) & 3, 2),
                "clut": clut,
                "slots": ref.get("slots", []),
                "paletteSlot": ref.get("paletteSlot"),
            }
        )


def particle_points(rows, *, hud=False):
    """Pack one-pixel plots and short, solid particle streaks in draw order."""
    if len(rows) % 2:
        return None
    vertices = rows[:, 18:].reshape(-1, 6, 6)
    xy = vertices[:, :, :2].view("<i2").astype("i4")
    size = xy[:, 2] - xy[:, 0]
    square = np.array(((0, 0), (1, 0), (1, 1), (0, 0), (1, 1), (0, 1)))
    colors = vertices[:, :, 4:]
    solid = (xy - xy[:, :1] == square * size[:, None]).all(axis=(1, 2))
    solid &= (colors == colors[:, :1]).all(axis=(1, 2))
    if hud:
        # Borders and gauges on the font page are also flat strips.
        points = vertices[solid & (size == 1).all(axis=1), 0]
    else:
        # Keep general geometry intact. Only expand solid streaks if the
        # result stays compact, never a large fill or gradient.
        count = size.max(axis=1)
        if (
            not solid.all()
            or not (size.min(axis=1) == 1).all()
            or count.sum() > 2 * len(count)
        ):
            return None
        points = np.repeat(vertices[:, 0], count, axis=0)
        offset = np.arange(len(points)) - np.repeat(count.cumsum() - count, count)
        points[:, :2] += (offset[:, None] * np.repeat(size > 1, count, axis=0)).astype(
            "<u2"
        )
    inside = (points[:, :2] < [320, 240]).all(axis=1)
    if inside.any():
        return encoded(points[inside].view("u1")[:, [0, 1, 2, 3, 8, 9, 10]].tobytes())
    return None


def geometry(rows, flags, u, v):
    """Turn consecutive triangles into one indexed, local-UV draw."""
    vertices = {}
    indices = []
    # The PSX uses an inclusive last column for a mirrored sprite. Enhanced
    # shifts the sampled rectangle one pixel to keep its trailing edge out.
    u -= int(bool(flags & FLIP_U))
    for x, y, s, t, r, g, b in VERTEX.iter_unpack(rows[:, 18:].tobytes()):
        if flags & TILE_SEAM:
            # psx.vert.glsl packs the scaled edge UV into each high byte.
            s, t = (s >> 8) & 255, (t >> 8) & 255
        point = (x, y, s - u, t - v, r, g, b)
        indices.append(vertices.setdefault(point, len(vertices)))
    return list(vertices), indices


def packets(rows):
    # Do not combine non-adjacent draws. Translucent effects depend on order.
    headers = rows[:, :18]
    changes = np.flatnonzero(np.any(headers[1:] != headers[:-1], axis=1))
    start = 0
    for end in changes + 1:
        yield rows[start:end]
        start = end
    if len(rows):
        yield rows[start:]


def draw_packet(rows, textures):
    header = HEADER.unpack_from(rows[0])
    _, flags, _, semi, u, v, tw, th, x, y, w, h, key, window = header
    page = flags & 31
    mode = 1 + ((flags >> 5) & 3) if semi & 1 else 0
    flat = bool(flags & FLAT)
    draw = {
        "layer": "primitive" if flat else "effect" if page >= 28 else "actor",
        "texture": None,
        "mode": mode,
        "sprite": bool(flags & SPRITE) or not flags & POLYGON,
        "vertices": [],
        "indices": [],
    }
    clip = [x, y, x + w, y + h]
    if clip != FULL:
        draw["clip"] = clip
    if flat and (page == 15 or (draw["sprite"] and len(rows) >= 128)):
        points = particle_points(rows, hud=page == 15)
        if points:
            draw["points"] = points
            return draw, 0
        if page == 15:
            return None, 0
    if not flat:
        if not key or window != 65535:
            # E.g. a direct frame-buffer read, with no editable render key.
            return None, len(rows)
        draw["texture"] = textures.add(header)
    draw["vertices"], draw["indices"] = geometry(rows, flags, u, v)
    if tw == 256 or th == 256:
        # A flipped sprite can lie wholly in the next 256-texel repeat.
        # Shift the entire draw together to preserve the interpolation.
        points = draw["vertices"]
        du = 256 if tw == 256 and min(p[2] for p in points) >= 256 else 0
        dv = 256 if th == 256 and min(p[3] for p in points) >= 256 else 0
        if du or dv:
            draw["vertices"] = [
                (x, y, s - du, t - dv, r, g, b) for x, y, s, t, r, g, b in points
            ]
    return draw, 0


def timeline(path, ticks, textures):
    if not path.stat().st_size or path.stat().st_size % (2 * WORDS):
        raise ValueError("Missing or incomplete GPU trace")
    rows = np.memmap(path, mode="r", dtype="<u2").reshape(-1, WORDS)
    times = rows[:, 0]
    if np.any(times[1:] < times[:-1]):
        raise ValueError("Non-monotonic GPU trace")
    # Guest draws are submitted before the next VBlank flips the display.
    ends = np.searchsorted(times, ticks)
    if not ends[0] or int(times[-1]) + 3 < ticks[-1]:
        raise ValueError("GPU trace does not cover the cast")
    starts = np.searchsorted(times, times[ends - 1])
    omitted = 0
    frames = []
    for start, end in zip(starts, ends, strict=True):
        frame = []
        for batch in packets(rows[start:end]):
            draw, skipped = draw_packet(batch, textures)
            omitted += skipped
            if draw:
                frame.append(draw)
        frames.append(frame)
    return frames, omitted


def export_cast(row, root, output, folder, catalog, report):
    ticks = clips.window(row)
    num = row["id"]
    textures = Textures(root, output, folder, catalog, row["draws"])
    frames, omitted = timeline(folder / "triangles.bin", ticks, textures)
    textures.pages.bind(frames, textures.publish_page)
    effect = [
        i
        for i, frame in enumerate(frames)
        if any(draw["layer"] == "effect" for draw in frame)
    ]
    keys = sorted({t["key"] for t in textures.entries if t["slots"]})
    if keys != sorted(row["draws"]):
        raise ValueError(
            f"GPU replay does not match verified spell keys for cast {num}"
        )
    count = sum(map(len, frames))
    if not count:
        raise ValueError(f"No editable geometry for cast {num}")
    data = {
        "version": 1,
        "id": num,
        "name": row["name"],
        "width": 320,
        "height": 240,
        "firstTick": ticks.start,
        "stride": ticks.step,
        "loaded": row["loaded"],
        "fps": clips.CLOCK / clips.PERIOD,
        "poster": ticks.index(row["tick"]),
        "proof": row["proof"],
        "archive": row["archive"],
        "archiveSha256": row["archiveSha256"],
        "phases": {
            "load": (row["loaded"] - ticks.start) // ticks.step,
            "firstDraw": min(effect, default=None),
            "lastDraw": max(effect, default=None),
            "finish": (row["loaded"] + clips.FINISHED[str(num)] - ticks.start)
            // ticks.step,
        },
        "textures": textures.entries,
        "frames": frames,
        "partial": bool(omitted),
        "omittedTriangles": omitted,
    }
    wav = folder / "audio.wav"
    if wav.is_file():
        flac = output / f"{num:03}.flac"
        data["pcmSha256"] = audio_track(wav, flac, ticks, report["vblanks"])
        data["audio"] = f"draw-stream/{flac.name}"
    path = output / f"{num:03}.json"
    write(path, data)
    return {
        "id": num,
        "name": row["name"],
        "path": path.name,
        "frames": len(frames),
        "draws": count,
        "keys": keys,
        "partial": bool(omitted),
        "omittedTriangles": omitted,
        "textures": len(textures.entries),
        "texels": sum(t["width"] * t["height"] for t in textures.entries),
        "bytes": path.stat().st_size,
    }


def build(args):
    draws = spell_draws.read(args.draws / "index.json")
    rows = sorted(draws["casts"], key=lambda row: row["id"])
    if args.ids:
        rows = [row for row in rows if row["id"] in args.ids]
        if {r["id"] for r in rows} != set(args.ids):
            raise ValueError("Choose direct replay IDs from the spell draw index")
    if not rows or len({r["id"] for r in rows}) != len(rows):
        raise ValueError("Missing or duplicate direct casts")
    args.work = args.casts / "evidence"
    args.direct = True
    catalog = {
        r["id"]: r for r in spell_draws.read(args.root / "originals/textures.json")
    }
    if args.output.exists():
        raise FileExistsError("Choose a fresh output directory")
    args.output.parent.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory(dir=args.output.parent) as tmp:
        stage = Path(tmp)
        output = stage / "draw-stream"
        (output / "textures").mkdir(parents=True)
        args.binary = spell_survey.observer(args.build, stage, draw_stream=True)

        def capture(row):
            archive = args.root / "work/t1-extracted/disc" / row["archive"]
            if not row.get("proof") or digest(archive) != row["archiveSha256"]:
                raise ValueError(f"Unverified or changed archive for cast {row['id']}")
            with tempfile.TemporaryDirectory(dir=stage) as scratch:
                folder = Path(scratch)
                begin = clips.window(row).start - 4
                (folder / "begin.bin").write_bytes(struct.pack("<H", begin))
                wav = None if args.no_audio else folder / "audio.wav"
                spell_draws.replay(args, row, folder, row["through"], audio=wav)
                report = spell_draws.verify(row, folder)
                if (
                    report["vblanks"] != row["through"]
                    or spell_draws.last_frame(row, report["images"]) < row["through"]
                    or (wav is not None and not wav.is_file())
                ):
                    raise ValueError(f"Incomplete or overlapping cast {row['id']}")
                return export_cast(row, args.root, output, folder, catalog, report)

        with ThreadPoolExecutor(args.jobs) as pool:
            result = []
            for item in pool.map(capture, rows):
                result.append(item)
                print(
                    f"{len(result)}/{len(rows)} {item['name']} {item['draws']} draws",
                    flush=True,
                )
        write(output / "index.json", {"version": 1, "casts": result})
        output.rename(args.output)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument(
        "--casts", type=Path, default=Path("build/validation/direct-casts/casts")
    )
    parser.add_argument("--draws", type=Path)
    parser.add_argument("--build", type=Path, default=paths.binary().parent.parent)
    parser.add_argument("--disc", type=Path)
    parser.add_argument("--ids", nargs="+", type=int)
    parser.add_argument("--jobs", type=int, choices=range(1, 7), default=2)
    parser.add_argument("--no-audio", action="store_true")
    args = parser.parse_args()
    args.root = args.root.resolve()
    args.draws = (args.draws or args.root / "work/spell-draws").resolve()
    args.casts = args.casts.resolve()
    args.output = args.output.resolve()
    args.build = args.build.resolve()
    args.disc = paths.require_disc(parser, args.disc).resolve()
    build(args)


if __name__ == "__main__":
    main()
