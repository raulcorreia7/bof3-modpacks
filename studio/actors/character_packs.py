"""Export a character's editable timelines and Enhanced texture overrides.

The renderer names a draw by the decoded, unmirrored cell, not a finished pose.
Resolve each cell against the source script, reconstruct the complete native pose
and compare it pixel-for-pixel before assigning any replacement. Keeping STP
distinct from image opacity is essential to reproduce the engine's FNV key.
"""

import argparse
import base64
import hashlib
import json
import re
import struct
from collections import Counter
from functools import cached_property, lru_cache
from io import BytesIO
from pathlib import Path
from typing import NamedTuple

import numpy as np
from PIL import Image

from pack_writer import write_pack
from texture_pack import capture_key

from ..styles import EDITIONS
from . import enemies
from .motion_tracks import Tracks


def read(path):
    return json.loads(path.read_bytes())


def lzss(source, count):
    """GFX_DecodeLzss uses a 512-byte ring with the first 494 bytes cleared."""
    out = bytearray(494)
    stream = iter(source)
    while len(out) < count + 494:
        flags = next(stream)
        for n in range(8):
            if flags & (1 << n):
                out.append(next(stream))
            else:
                lo, hi = next(stream), next(stream)
                pos = (lo | ((hi & 16) << 4)) - (len(out) & 511)
                if pos >= 0:
                    pos -= 512
                for _ in range((hi & 15) + 3):
                    out.append(out[pos])
            if len(out) >= count + 494:
                break
    return bytes(out[494 : 494 + count])


def texels(section, table, index):
    start = table + struct.unpack_from("<I", section, table + 4 * index)[0]
    width, height, kind = struct.unpack_from("<HHI", section, start)
    count = width * height * 2
    if not 0 < count <= 65536:
        raise ValueError("Invalid actor texture size")
    if kind == 1:
        words = np.frombuffer(section, "<u4", (count + 5) // 6, start + 8)
        raw = (
            ((words[:, None] >> np.array([0, 5, 10, 16, 21, 26], dtype=np.uint32)) & 31)
            .astype("uint8")
            .ravel()[:count]
        )
    elif kind == 2:
        raw = np.frombuffer(lzss(section[start + 12 :], count), dtype=np.uint8)
    else:
        raw = np.frombuffer(section, dtype=np.uint8, count=count, offset=start + 8)
    return raw.reshape(height, width * 2)


class Cell(NamedTuple):
    x: int
    y: int
    flip: bool
    pixels: np.ndarray
    skipped: str = ""
    battle: np.ndarray | None = None

    def variants(self):
        yield "key", self.pixels
        if self.battle is not None:
            yield "battleKey", self.battle


def cells_for(atlas, cells, anchor, upload=0, *, indexed=False):
    indices, colors = atlas
    for x, y, u, v, w, h, flip in cells:
        patch = indices[v : v + h, u : u + w]
        issue = ""
        if patch.shape != (h, w):
            # T2 leaves pixels outside the upload transparent. Previous VRAM
            # contents at runtime are unknown. Never synthesize such a draw key.
            issue = f"Cell {w}x{h} at {u},{v} exceeds upload {indices.shape[1]}x{indices.shape[0]}"
            pixels = np.zeros((h, w, 4), np.uint8)
            pixels[: patch.shape[0], : patch.shape[1]] = colors[patch]
        elif patch.max() >= len(colors):
            # PL034 and PL349 contain index 43. Reproduce the prepared preview
            # marker to verify the rest of the pose, excluding this cell.
            issue = f"Palette index {patch.max()} exceeds {len(colors)} entries"
            pixels = colors[np.minimum(patch, len(colors) - 1)]
            pixels[patch >= len(colors)] = [255, 0, 255, 255]
        else:
            pixels = colors[patch]
        # GFX_PaletteUploadRows sets STP on *indices* 1..stride-1. Retain
        # the unmodified field / pre-battle key as well. A color-based mask
        # would incorrectly omit any black entries at nonzero indices.
        battle = None
        if upload and not issue:
            marked = (patch != 0) & (patch < upload)
            if np.any(marked & (pixels[:, :, 3] != 128)):
                battle = pixels.copy()
                battle[marked, 3] = 128
        cell = Cell(x + anchor[0], y + anchor[1], flip, pixels, issue, battle)
        yield (cell, patch, upload) if indexed else cell


class Catalog:
    def __init__(self, root):
        self.root = root
        self.t1 = root / "work/t1-extracted"
        self.sheets = read(root / "characters.json")["sheets"]

    @cached_property
    def shapes(self):
        return enemies.sizes(self.t1 / "disc/SLUS_004.22")

    @cached_property
    def encounters(self):
        return read(self.root / "enemy-sources.json")["sheets"]

    @cached_property
    def assets(self):
        return enemies.assets(self.t1 / "catalog")


class LayerSource:
    """Load the image and animation tables of a party bank or field actor."""

    def __init__(self, catalog, bank, doc):
        self.catalog = catalog
        self.bank = bank
        self.doc = doc
        self.meta = doc["meta"]
        self.hero = self.meta.get("bof3")
        self.tiles = {}
        self.clips = {}
        if self.hero:
            source = self.hero["source"]
            self.anchor = tuple(self.hero["origin"][k] for k in ("x", "y"))
            path = (
                catalog.t1
                / "catalog/character-sprites"
                / Path(source).with_suffix("")
                / self.hero["payload"]
            )
            raw = path.read_bytes()
            offset = (
                struct.unpack_from("<I", raw, self.hero["section"] * 4)[0]
                if raw[:4] == b"\x0c\0\0\0"
                else 0
            )
            self.section = memoryview(raw)[offset:]
            self.images, palettes, self.scripts = struct.unpack_from(
                "<3I", self.section
            )
            pal = palettes + struct.unpack_from("<I", self.section, palettes)[0]
            colors = np.frombuffer(self.section, "<u2", 32, pal)
            self.palette_words = colors
            rgb = (colors[:, None] >> np.array([0, 5, 10], dtype=np.uint16)) & 31
            alpha = np.where(colors == 0, 0, np.where(colors & 0x8000, 128, 255))
            self.palette = np.column_stack(((rgb << 3) | (rgb >> 2), alpha)).astype(
                "uint8"
            )
        else:
            origin = catalog.encounters[bank]["origins"][0]
            self.anchor = tuple(self.meta["anchor"])
            self.actor = origin["actor"]["id"]
            self.actors = {a["id"]: a for a in origin.get("layers", [origin["actor"]])}
            files = catalog.assets[origin["archive"]]
            self.sections = read(files["0x800d3800"].with_suffix(".json"))["sections"]
            self.page = enemies.page_indices(files["0x0e001000"])
            self.clut = np.fromfile(files["0x80035800"], dtype="<u2")

    def layer(self, scene, slot, step, offset=(0, 0), *, indexed=False):
        if self.hero:
            entry = self.hero["animations"][slot]
            image = entry["image"]
            number = entry["animation"]
            if image not in self.tiles:
                self.tiles[image] = (
                    texels(self.section, self.images, image),
                    self.palette,
                )
            if number not in self.clips:
                start = (
                    self.scripts
                    + struct.unpack_from("<H", self.section, self.scripts + 2 * number)[
                        0
                    ]
                )
                # Some field scripts end with a branch outside the displayed
                # steps. Follow the actual step indices saved by the T2 reader.
                data = self.section[start:]
                table = 2 + 2 * data[1]
                poses = []
                for off in struct.unpack_from(f"<{data[0]}H", data, table):
                    cursor = table + off
                    pose = []
                    for i in range(data[cursor]):
                        shape, x, y, u, v = struct.unpack_from(
                            "BbbBB", data, cursor + 1 + 5 * i
                        )
                        pose.append(
                            (
                                x,
                                y,
                                u,
                                v,
                                *self.catalog.shapes[shape & 15],
                                bool(shape & 128),
                            )
                        )
                    poses.append(pose)
                steps = [(data[3 + i * 2], 0) for i in entry["steps"]]
                self.clips[number] = poses, steps, None
        else:
            actor = self.actors[scene]
            section = self.sections[actor["script_section"]]
            image = scene
            record = section["slots"][slot]
            number = scene, record
            if image not in self.tiles:
                self.tiles[image] = enemies.lookup(self.page, self.clut, actor)
            if number not in self.clips:
                self.clips[number] = enemies.animation(
                    bytes.fromhex(section["records"][record]), self.catalog.shapes
                )
        poses, steps, _ = self.clips[number]
        anchor = self.anchor[0] + offset[0], self.anchor[1] + offset[1]
        # Battle flow uploads 32-color party banks and all live enemies
        # except BATTLE_ENC_ELDER. The field-only actors keep their own CLUT.
        if self.hero:
            upload = 32 if self.bank.startswith("bplchar_") else 0
        elif self.bank.startswith("enemy_148_"):
            upload = 0
        else:
            upload = (0, 256, 32, 64, 128)[actor["texture_mode"]]
        yield from cells_for(
            self.tiles[image], poses[steps[step][0]], anchor, upload, indexed=indexed
        )

    def cells(self, clip, step):
        tag = self.meta["frameTags"][clip]
        if self.hero:
            yield from self.layer(None, clip, step)
        elif self.actor == 781 and clip == 0 and len(self.actors) > 1:
            # Boss055 attaches the lower, upper and core layers in this order.
            for scene, slot, delta in (
                (781, 0, (-47, 41)),
                (780, 1, (-60, -73)),
                (780, 0, (0, 0)),
            ):
                yield from self.layer(scene, slot, step, delta)
        else:
            yield from self.layer(tag.get("scene", self.actor), tag["slots"][0], step)


def compose(cells, size):
    pixels = np.zeros((size[1], size[0], 4), np.uint8)
    owners = np.full(pixels.shape[:2], -1, dtype=np.int32)
    for i, (x, y, flip, cell, _, _) in enumerate(cells):
        h, w = cell.shape[:2]
        source = cell[:, ::-1] if flip else cell
        visible = source[:, :, 3] != 0
        pixels[y : y + h, x : x + w][visible] = source[visible]
        owners[y : y + h, x : x + w][visible] = i
    return pixels, owners


def render_bytes(rgba):
    raw = bytearray(rgba)
    raw[3::4] = bytes(255 if v == 128 else 0 for v in raw[3::4])
    return bytes(raw)


@lru_cache(maxsize=16384)
def key_for(width, height, rgba):
    raw = render_bytes(rgba)
    return capture_key(width, height, raw), hashlib.sha256(raw).hexdigest()


def encode(image):
    stream = BytesIO()
    image.save(stream, format="PNG", compress_level=4)
    return stream.getvalue()


def scaled(image, scale):
    if scale == 1:
        return image
    return image.resize(
        (scale * image.width, scale * image.height), Image.Resampling.NEAREST
    )


def revised(data, size):
    with Image.open(BytesIO(data), formats=["PNG"]) as image:
        if image.is_animated or image.size != size:
            raise ValueError(f"Expected a single {size[0]} × {size[1]} PNG")
        return image.convert("RGBA")


class Draws:
    """Project the topmost visible texels back onto each shared, unflipped draw."""

    def __init__(self, root):
        index = root / "originals/textures.json"
        rows = read(index) if index.exists() else []
        self.indexed = {row["id"]: row["source_sha256"] for row in rows}
        self.observed = {row["id"] for row in rows if row.get("observed", True)}
        self.pixels = {}
        self.report = {}
        self.failed = {}

    def add(self, cells, original, image, edited, ref, geometry=None):
        px, owners = compose(cells, original.size)
        if original.tobytes() != px.tobytes():
            raise ValueError("Original pose differs from the decoded cells")
        target = np.asarray(image)
        keys = set()
        for i, item in enumerate(cells):
            if item.skipped:
                continue
            x, y = item.x, item.y
            h, w = item.pixels.shape[:2]
            mask = owners[y : y + h, x : x + w] == i
            if not mask.any():
                continue
            patch = target[y * 4 : (y + h) * 4, x * 4 : (x + w) * 4]
            visible = mask.repeat(4, 0).repeat(4, 1) & (patch[:, :, 3] > 0)
            if item.flip:
                patch = patch[:, ::-1]
                visible = visible[:, ::-1]
            record = {"x": x, "y": y, "flip": item.flip}
            for kind, cell in item.variants():
                key, sha = key_for(w, h, cell.tobytes())
                self.paint(key, sha, cell, patch, visible, edited, ref)
                keys.add(key)
                record[kind] = key
            if geometry is not None:
                geometry.append(record)
        return sorted(keys)

    def paint(self, key, sha, cell, patch, visible, edited, ref):
        h, w = cell.shape[:2]
        if key in self.failed:
            return
        if key in self.indexed and self.indexed[key] != sha:
            self.failed[key] = "Capture digest mismatch"
            return
        if key not in self.pixels:
            self.report[key] = {
                "sha256": sha,
                "observed": key in self.observed,
                "first": ref,
            }
            rgb = cell[:, :, :3].repeat(4, 0).repeat(4, 1)
            self.pixels[key] = rgb, np.zeros((h * 4, w * 4), np.uint8)
        rgb, priority = self.pixels[key]
        if self.report[key]["sha256"] != sha:
            self.failed[key] = "Different raw cells have the same key"
            return
        # Neighboring poses can produce slightly different upscaler edge
        # colors. Prefer the first pose, unless an artist authored a change.
        rank = 2 if edited else 1
        if edited and np.any(
            visible & (priority == 2) & (patch[:, :, :3] != rgb).any(axis=2)
        ):
            self.failed[key] = "Conflicting edited pixels on a shared cell"
            return
        take = visible & (priority < rank)
        rgb[take] = patch[take, :3]
        priority[take] = rank

    def packages(self, character, edition, selection):
        slug = re.sub("[^a-z0-9]+", "-", character.lower()).strip("-")[:40]
        suffix = hashlib.sha256(json.dumps(selection).encode()).hexdigest()[:8]
        entries = {}
        number = 1
        for key in sorted(self.pixels):
            if key in self.failed:
                continue
            entries[f"media/render/{key}.png"] = encode(
                Image.fromarray(self.pixels[key][0])
            )
            if len(entries) == 512:
                yield package(entries, slug, edition, suffix, number)
                entries = {}
                number += 1
        if entries:
            yield package(entries, slug, edition, suffix, number)


def package(entries, slug, edition, suffix, number):
    name = f"actor-{slug}-{edition}-{suffix}-{number:02}"
    label = f"{slug.replace('-', ' ').title()} · {edition.title()} · {number:02}"
    entries["mod.toml"] = (
        f'api_version = 1\nid = "{name}"\nname = "{label}"\ntextures = true\n'.encode()
    )
    stream = BytesIO()
    write_pack(stream, entries)
    return f"mods/{name}.pk4", stream.getvalue()


def integer(value, lo, hi):
    if type(value) is not int or not lo <= value <= hi:
        raise ValueError(f"Expected an integer in {lo}…{hi}")
    return value


def requests(catalog, recipe):
    if (
        not isinstance(recipe, dict)
        or recipe.get("version") != 1
        or recipe.keys() - {"version", "character", "edition", "clips", "edits"}
    ):
        raise ValueError("Invalid character recipe")
    character = recipe["character"]
    if recipe["edition"] not in ("original", *EDITIONS):
        raise ValueError("Unknown edition")
    available = {}
    aliases = {}
    for folder, sheet in catalog.sheets.items():
        if sheet["character"] != character:
            continue
        if not re.fullmatch(r"[a-z0-9_]+-s[0-9]+", folder):
            raise ValueError("Invalid character sheet")
        for i, tag in enumerate(sheet["animations"]):
            key = f"{folder}#{i}"
            available[key] = tag
            aliases.setdefault(tag["canonical"], []).append(key)
    requested = recipe.get("clips", list(available))
    if (
        not isinstance(requested, list)
        or not requested
        or any(not isinstance(key, str) or key not in available for key in requested)
    ):
        raise ValueError("Choose clips from one character")
    # Keep every original dispatch address, but export each exact timeline once.
    edits = recipe.get("edits", {})
    if not isinstance(edits, dict):
        raise TypeError("Invalid edit list")
    selected = {}
    for key in requested:
        tag = available[key]
        canonical = tag["canonical"]
        folder, _ = key.split("#")
        if canonical not in selected or (
            edits
            and any(f"{folder}:{n}" in edits for n in range(tag["from"], tag["to"] + 1))
        ):
            selected[canonical] = key
    for canonical, key in selected.items():
        yield key, available[key], aliases[canonical]


def json_bytes(data):
    return (json.dumps(data, ensure_ascii=False, indent=2) + "\n").encode()


def base_frame(root, folder, native, row, edition):
    if edition == "original":
        return native.copy()
    if not re.fullmatch(r"[0-9]+\.png", row["file"]):
        raise ValueError("Invalid crop filename")
    base = (
        root / "frames" if edition == "bicubic" else root / "sprite-editions" / edition
    )
    canvas = Image.new("RGBA", tuple(row["size"]))
    with Image.open(base / folder / row["file"]) as raw:
        canvas.paste(raw.convert("RGBA"), tuple(row["offset"]))
    return canvas


def load_edit(edit, base):
    if not isinstance(edit, dict) or edit.keys() - {"duration", "dx", "dy", "png"}:
        raise ValueError("Unknown frame edit")
    if "png" not in edit:
        return base
    if not isinstance(edit["png"], str):
        raise TypeError("Invalid PNG data")
    return revised(base64.b64decode(edit["png"], validate=True), base.size)


def book(root, catalog, folder):
    bank, section = folder.rsplit("-s", 1)
    directory = root / "work/t2-prepared/sprites" / bank
    doc = read(directory / f"s{section}.json")
    frames = read(root / "frames" / folder / "frames.json")
    return (
        LayerSource(catalog, bank, doc),
        frames["frames"],
        directory / f"s{section}_frames",
    )


def build(root, recipe, output):
    """Write a deterministic character ZIP from server-safe IDs and inline edits."""
    catalog = Catalog(root)
    clips = list(requests(catalog, recipe))
    edition = recipe["edition"]
    character = recipe["character"]
    edits = recipe.get("edits", {})
    pending = set(edits)
    scale = 1 if edition == "original" else 4
    project = {
        "version": 1,
        "character": character,
        "edition": edition,
        "scale": scale,
        "clips": [],
    }
    draws = Draws(root)
    tracks = Tracks()
    files = {}
    stats = Counter()
    source = lru_cache(maxsize=3)(lambda folder: book(root, catalog, folder))
    for key, tag, aliases in clips:
        folder, i = key.split("#")
        index = int(i)
        src, rows, native = source(folder)
        archive = src.hero["source"] if src.hero else src.meta["source"]
        timeline = {
            "id": key,
            "name": tag["name"],
            "aliases": aliases,
            "archive": archive,
            "anchor": src.anchor,
            "loopFrom": tag.get("loopFrom", tag["from"]) - tag["from"],
            "frames": [],
        }
        project["clips"].append(timeline)
        for step, n in enumerate(range(tag["from"], tag["to"] + 1)):
            ref = f"{folder}:{n}"
            pending.discard(ref)
            edit = edits.get(ref, {})
            with Image.open(native / f"{n:04}.png") as raw:
                original = raw.convert("RGBA")
            base = base_frame(root, folder, original, rows[n], edition)
            image = load_edit(edit, base)
            revised_pixels = image.tobytes() != base.tobytes()
            payload = encode(image)
            filename = "frames/" + hashlib.sha256(payload).hexdigest() + ".png"
            files.setdefault(filename, payload)
            frame = {
                "source": ref,
                "file": filename,
                "size": image.size,
                "duration": integer(
                    edit.get("duration", rows[n]["duration"]), 1, 60000
                ),
                "dx": integer(edit.get("dx", 0), -4096, 4096),
                "dy": integer(edit.get("dy", 0), -4096, 4096),
            }
            if frame["dx"] or frame["dy"] or frame["duration"] != rows[n]["duration"]:
                stats["timelineEdits"] += 1
            if revised_pixels:
                stats["artEdits"] += 1
            try:
                cells = list(src.cells(index, step))
                issues = [cell.skipped for cell in cells if cell.skipped]
                if issues:
                    frame["skippedCells"] = issues
                    stats["skippedCells"] += len(issues)
                frame["cells"] = []
                keys = draws.add(
                    cells,
                    original,
                    scaled(image, 4 // scale),
                    revised_pixels,
                    ref,
                    frame["cells"],
                )
                frame["keys"] = keys
                if not keys:
                    frame["unmapped"] = (
                        "No verified sprite cells"
                        if issues
                        else "No visible sprite pixels"
                    )
                elif issues:
                    stats["partial"] += 1
            except (ValueError, IndexError) as error:
                frame["unmapped"] = str(error)
            stats["frames"] += 1
            if "unmapped" in frame:
                stats["unmapped"] += 1
            timeline["frames"].append(frame)
        tracks.add(src, index, timeline)
    if pending:
        raise ValueError("Edits must use selected source frame IDs")
    mods = dict(draws.packages(character, edition, [c["id"] for c in project["clips"]]))
    stats.update(
        {
            "clips": len(clips),
            "uniqueImages": len(files),
            "packs": len(mods),
            "observed": sum(
                v["observed"] for k, v in draws.report.items() if k not in draws.failed
            ),
            "renderKeys": len(draws.report.keys() - draws.failed.keys()),
            "skippedKeys": len(draws.failed),
        }
    )
    files.update(mods)
    files.update(tracks.files())
    motion = Counter(c["motion"] for c in project["clips"] if "motion" in c)
    if motion:
        stats["motionClips"] = motion["exported"]
        stats["motionSkipped"] = motion["unsupported"] + motion["conflict"]
    files["project.json"] = json_bytes(project)
    files["mapping.json"] = json_bytes(
        {"stats": stats, "draws": draws.report, "skipped": draws.failed}
    )
    files["README.txt"] = instructions(stats).encode()
    output.parent.mkdir(exist_ok=True, parents=True)
    with output.open("xb") as target:
        write_pack(target, files)
    return output


def instructions(stats):
    return f"""BOF3 Studio character project

{stats["clips"]} timelines, {stats["frames"]} steps, {stats["uniqueImages"]} shared editable PNGs.
{stats["renderKeys"]} Enhanced draw keys. {stats["observed"]} also match an indexed capture.
{stats["skippedKeys"]} conflicting keys skipped. {stats["unmapped"]} steps have no mapped draws.
{stats["partial"]} partially mapped steps. See skippedCells in project.json for
out-of-bounds uploads and palette indices. Studio verifies the prepared pose
using transparent padding or the magenta placeholder but excludes those cells
from the engine pack because the corresponding VRAM bytes are unknown.

Copy the PK4 files in mods/ to your Enhanced mods directory. Enable them and use
4× texture scaling with the All policy. Disable overlapping texture packs first.
An override affects every matching cell, including reuse by other characters.
mapping.json distinguishes observed keys from reconstructed, pixel-checked
source cells. A reconstructed key can only apply if the game draws that cell
with the same palette. No game capture is implied for those keys.

Edit the PNGs at their existing sizes. Shared PNGs update all references.
For a separate pose, copy its PNG in frames/ and update file in project.json.
Source IDs use zero-based sheet steps. Anchor, dx/dy and cell x/y use legacy
pixels. Cell positions are measured from the canvas top left, in draw order.
Each key gives the original width and height before horizontal flip. If
battleKey appears, a separate replacement covers the battle palette's STP
bits alongside the original colors for field or pre-battle draws. Scale
the positions by the project scale for the PNG. Duration is milliseconds.
Texture PK4s replace RGB on existing sprite cells. Enhanced keeps coverage,
transparency and the original animation script. Keep mapping.json with the sources.

Optional display offsets
{stats["motionClips"]} exported motions, {stats["motionSkipped"]} unsupported or conflicting motions.
If included, mount the separate pack in a motion-capable Enhanced build with
--pack path/to/motion/offsets.pk4. Use one offsets pack at a time.
Only validated hero animation banks qualify. Keep dx/dy within ±32 legacy
pixels. Linear interpolation runs on native animation ticks. Edited durations
weight the curve without changing pose timing, hit detection or simulation.
Matching bank and script copies share the effect. Each offset-bearing clip in
project.json records exported, unsupported or conflict under motion.
Enemy offsets and alternate silhouettes stay in the editable project.

Rebuild from the extracted directory using the Studio CLI
python -m studio character_packs ROOT character.zip --project project.json
"""


def from_project(path):
    doc = read(path)
    recipe = {
        "version": 1,
        "character": doc["character"],
        "edition": doc["edition"],
        "clips": [],
        "edits": {},
    }
    for clip in doc["clips"]:
        recipe["clips"].append(clip["id"])
        for frame in clip["frames"]:
            name = frame["file"]
            if not re.fullmatch(r"frames/[A-Za-z0-9_-]+\.png", name):
                raise ValueError("Use a local frames/*.png file")
            data = (path.parent / name).read_bytes()
            edit = {k: frame[k] for k in ("duration", "dx", "dy")}
            edit["png"] = base64.b64encode(data).decode()
            recipe["edits"][frame["source"]] = edit
    return recipe


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("output", type=Path, nargs="?")
    select = parser.add_mutually_exclusive_group(required=True)
    select.add_argument(
        "--list", action="store_true", help="List character names and sheet IDs"
    )
    select.add_argument("--character")
    select.add_argument("--recipe", type=Path, help="Studio selection JSON")
    select.add_argument("--project", type=Path, help="Extracted project.json")
    parser.add_argument("--edition", choices=("original", *EDITIONS), default="revamp")
    parser.add_argument(
        "--clip", action="append", help="Repeat SHEET#TAG to select individual motions"
    )
    parser.add_argument(
        "--sheet", action="append", help="Include all motions from a sheet ID"
    )
    args = parser.parse_args()
    if args.list:
        for folder, sheet in Catalog(args.root).sheets.items():
            print(f"{sheet['character']}\t{folder}\t{len(sheet['animations'])}")
        return
    if not args.output:
        parser.error("Choose an output ZIP")
    if (args.sheet or args.clip) and not args.character:
        parser.error("Use --sheet and --clip with --character")
    if args.recipe:
        recipe = read(args.recipe)
        # Native Studio keeps large edits alongside the recipe. Resolve these
        # only for a local CLI invocation, never in the browser POST endpoint.
        for edit in recipe.get("edits", {}).values():
            if "pngFile" in edit:
                name = edit.pop("pngFile")
                if not re.fullmatch(r"[0-9]+\.png", name):
                    raise ValueError("Expected a numbered local PNG file")
                edit["png"] = base64.b64encode(
                    (args.recipe.parent / name).read_bytes()
                ).decode()
    elif args.project:
        recipe = from_project(args.project)
    else:
        sheets = Catalog(args.root).sheets
        names = {sheet["character"] for sheet in sheets.values()}
        matches = [
            name
            for name in names
            if args.character.casefold()
            in (name.casefold(), name.split(" · #")[0].casefold())
        ]
        if len(matches) != 1:
            parser.error("Choose a unique character name from --list")
        recipe = {"version": 1, "character": matches[0], "edition": args.edition}
        selected = args.clip or []
        for folder in args.sheet or []:
            if folder not in sheets or sheets[folder]["character"] != matches[0]:
                parser.error("Choose a sheet belonging to this character")
            selected.extend(
                f"{folder}#{i}" for i in range(len(sheets[folder]["animations"]))
            )
        if selected:
            recipe["clips"] = selected
    print(build(args.root, recipe, args.output))


if __name__ == "__main__":
    main()
