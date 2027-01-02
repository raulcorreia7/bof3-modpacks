"""Lossless PS1 CLUT interchange and verified 4× render-key recoloring."""

import argparse
import gzip
import hashlib
import json
import re
import struct
import tempfile
from collections import Counter, defaultdict
from io import BytesIO
from pathlib import Path
from zipfile import ZipFile

import numpy as np
from PIL import Image

from pack_writer import resolve_pack, write_pack
from terrain_faithful import rgba
from texture_pack import capture_key

from ..actors import character_packs, enemies
from ..project import spell_palettes
from ..styles import EDITION_INFO, installed
from ..textures import cook, dimensions
from ..verify import verify_pack
from . import icons

FORMAT = "bof3-clut-v1"
ID = re.compile(r"[a-z0-9_]+_slot[0-9]+")
TYPES = ("json", "clut", "png", "gpl", "pal")


def checked_words(values, size):
    if (
        not isinstance(values, list)
        or len(values) != size
        or any(type(n) is not int or not 0 <= n <= 65535 for n in values)
    ):
        raise ValueError(
            f"Expected {size} unsigned 16-bit words in original index order"
        )
    return values


def rgb(word):
    return tuple(
        (v << 3) | (v >> 2) for v in [(word >> shift) & 31 for shift in (0, 5, 10)]
    )


def recolor(word, channels, alpha=None):
    if any(not 0 <= v <= 255 for v in channels):
        raise ValueError("RGB channels must be between 0 and 255")
    if alpha == 0:
        return 0
    color = sum(
        (v >> 3) << shift for v, shift in zip(channels, (0, 5, 10), strict=True)
    )
    # RGB-only editors cannot distinguish transparent zero from STP black.
    if color == 0:
        return 0 if alpha is None and word == 0 else 0x8000
    return (word & 0x8000) | color


def document(record, words):
    return {
        "format": FORMAT,
        "id": record["id"],
        "sha256": record["sha256"],
        "words": words,
    }


def encode(record, words, kind):
    checked_words(words, len(record["words"]))
    if kind == "json":
        return json.dumps(document(record, words), separators=(",", ":")).encode()
    if kind == "clut":
        return struct.pack(f"<{len(words)}H", *words)
    if kind == "png":
        strip = Image.new("RGBA", (16, len(words) // 16))
        strip.putdata([(*rgb(n), 255 if n else 0) for n in words])
        buf = BytesIO()
        strip.save(buf, "PNG")
        return buf.getvalue()
    if kind == "gpl":
        lines = ["GIMP Palette", "Name: " + record["id"], "Columns: 16", "#"]
    elif kind == "pal":
        lines = ["JASC-PAL", "0100", str(len(words))]
    else:
        raise ValueError("Use JSON, CLUT, PNG, GPL or PAL")
    for i, word in enumerate(words):
        label = f"\tIndex {i:04d}" if kind == "gpl" else ""
        lines.append(" ".join(map(str, rgb(word))) + label)
    return (("\r\n" if kind == "pal" else "\n").join(lines) + "\n").encode()


def decode(record, raw, kind):
    original = record["words"]
    size = len(original)
    if kind == "json":
        item = json.loads(raw)
        if not isinstance(item, dict) or any(
            item.get(k) != v for k, v in document(record, None).items() if k != "words"
        ):
            raise ValueError("JSON source or palette identity does not match")
        return checked_words(item.get("words"), size)
    if kind == "clut":
        if len(raw) != 2 * size:
            raise ValueError(f"Expected {2 * size} bytes of little-endian CLUT data")
        return list(struct.unpack(f"<{size}H", raw))
    if kind == "png":
        with Image.open(BytesIO(raw)) as image:
            if (
                image.format != "PNG"
                or image.size != (16, size // 16)
                or image.is_animated
            ):
                raise ValueError(f"Expected a 16 × {size // 16} swatch PNG")
            return [
                recolor(old, pixel[:3], pixel[3])
                for old, pixel in zip(
                    original,
                    np.asarray(image.convert("RGBA")).reshape(-1, 4).tolist(),
                    strict=True,
                )
            ]
    lines = [
        line.strip() for line in raw.decode("utf-8-sig").splitlines() if line.strip()
    ]
    if kind == "gpl" and lines[:1] == ["GIMP Palette"]:
        rows = [s for s in lines[1:] if not s.startswith(("Name:", "Columns:", "#"))]
    elif kind == "pal" and lines[:3] == ["JASC-PAL", "0100", str(size)]:
        rows = lines[3:]
    else:
        raise ValueError("Expected GIMP GPL or JASC-PAL 0100")
    if len(rows) != size:
        raise ValueError(f"Expected {size} swatches")
    return [
        recolor(old, tuple(map(int, line.split()[:3])))
        for old, line in zip(original, rows, strict=True)
    ]


def sources(catalog):
    with (catalog / "assets.jsonl").open() as stream:
        return [
            r
            for r in map(json.loads, stream)
            if (r["role"] == "raw" and r["type"] in ("palette", "texture"))
            or r["type"] == "character-sprites"
        ]


def raw_bytes(catalog, entry):
    data = (catalog / entry["output"]).read_bytes()
    if hashlib.sha256(data).hexdigest() != entry["sha256"]:
        raise ValueError(f"Source digest mismatch for {entry['output']}")
    return data


def palette_id(row):
    name = (
        Path(row["source"])
        .with_suffix("")
        .relative_to("BIN")
        .as_posix()
        .lower()
        .replace("/", "_")
    )
    slug = f"{name}_slot{row['slot']}"
    if not ID.fullmatch(slug):
        raise ValueError("Invalid palette identifier")
    return slug


def terrain_rects(path):
    """Read the actual drawable UV quads. T2 uses four texel-center UVs per quad."""
    raw = path.read_bytes()
    if raw[:4] != b"glTF":
        raise ValueError(f"Invalid GLB {path}")
    end = 20 + struct.unpack_from("<I", raw, 12)[0]
    doc = json.loads(raw[20:end])
    for primitive in doc["meshes"][0]["primitives"]:
        material = doc["materials"][primitive["material"]]
        if "baseColorTexture" not in material["pbrMetallicRoughness"]:
            continue
        extra = material["extras"]["bof3"]
        page, y = extra["page"]
        x, clut = extra["clut"]
        if x or y != 256 or page < 320:
            continue
        a = doc["accessors"][primitive["attributes"]["TEXCOORD_0"]]
        view = doc["bufferViews"][a["bufferView"]]
        if (
            a["componentType"] != 5126
            or a["type"] != "VEC2"
            or a["count"] % 4
            or view.get("byteStride")
        ):
            raise ValueError(f"Unexpected UV packing in {path}")
        uv = np.frombuffer(
            raw,
            "<f4",
            count=a["count"] * 2,
            offset=end + 8 + view.get("byteOffset", 0) + a.get("byteOffset", 0),
        )
        uv = np.rint(uv.reshape(-1, 4, 2) * 256).astype(np.int32)
        rectangles = set()
        for (u, v), (r, b) in zip(
            uv.min(axis=1).tolist(), uv.max(axis=1).tolist(), strict=True
        ):
            if r - u == 15 and b - v == 15:
                rectangles.add((u, v, 16, 16))
            if u // 64 == r // 64 and v // 32 == b // 32:
                rectangles.add((u // 64 * 64, v // 32 * 32, 64, 32))
        yield page, clut - 483, sorted(rectangles)


def terrain(root, catalog, entry, texture):
    # Same upload order and page offsets as terrain_faithful.read_area/layer.
    grid = (
        np.frombuffer(raw_bytes(catalog, texture), np.uint8)
        .reshape(8, 16, 32, 64)
        .transpose(0, 2, 1, 3)
        .reshape(256, 1024)
    )
    name = palette_id(entry).split("_slot")[0]
    mesh = root / f"work/t2-prepared/meshes/{name}.glb"
    for page, bank, rects in terrain_rects(mesh):
        offset = (page - 320) * 2
        for x, y, w, h in rects:
            tile = grid[y : y + h, offset + x : offset + x + w]
            if tile.shape == (h, w):
                yield bank * 256, tile, f"Page {page} · {x}, {y}"


def battle_actors(root):
    # Only encounters with a known battle upload are eligible for the STP variant.
    tables = defaultdict(set)
    sheets = defaultdict(dict)
    origins = root / "enemy-sources.json"
    if origins.is_file():
        for bank, sheet in json.loads(origins.read_bytes())["sheets"].items():
            first = sheet["origins"][0]
            sheets[first["archive"]][bank + "-s0"] = (
                first["actor"]["id"],
                sheet["name"],
            )
            if not bank.startswith("enemy_148_"):
                for origin in sheet["origins"]:
                    for actor in origin.get("layers", [origin["actor"]]):
                        tables[origin["archive"]].add(actor["id"])
    return tables, sheets


def actor_cells(files, words, dimensions, battle=()):
    """Follow retail area actor selectors. Ignore unsupported scripts and out-of-arena cells."""
    grid = enemies.page_indices(files["0x0e001000"])
    strips = json.loads(files["0x800d3800"].with_suffix(".json").read_bytes())[
        "sections"
    ]
    table = json.loads(files["0x800e3800"].with_suffix(".json").read_bytes())
    for item in table:
        mode = item["texture_mode"]
        if mode not in (1, 2, 3, 4) or item["texture_page"] not in (7, 9, 11, 13):
            continue
        stride = (0, 256, 32, 64, 128)[mode]
        start = (item["clut_select"] & 255) * stride - 4096
        if start < 0 or start + stride > len(words):
            continue
        if item["script_section"] >= len(strips):
            continue
        uv, _ = enemies.lookup(grid, np.asarray(words, "<u2"), item)
        cells = set()
        for raw in strips[item["script_section"]]["records"]:
            try:
                frames, _, _ = enemies.animation(bytes.fromhex(raw), dimensions)
            except (ValueError, IndexError, struct.error):
                continue
            for frame in frames:
                for _x, _y, u, v, w, h, _flip in frame:
                    cells.add((u, v, w, h))
        for u, v, w, h in sorted(cells):
            tile = uv[np.ix_(np.arange(v, v + h) % 256, np.arange(u, u + w) % 256)]
            if tile.size and int(tile.max()) < 256 - start % 256:
                yield (
                    start,
                    tile,
                    f"Actor {item['id']}",
                    stride if item["id"] in battle else 0,
                )


def font_sources(original):
    """Keep palette sample links stable across different capture orders."""
    page = (
        row
        for row in original
        if row["bpp"] == 0
        and row["page_x"] == 960
        and row["page_y"] == 0
        and 0x7800 <= row["clut"] < 0x7810
    )
    return sorted(page, key=lambda row: row["id"])


def font_cells(root, catalog, words, original):
    """Find exact captured UI subrects. Repeated matches must agree on every palette index."""
    sheet = icons.sheet(catalog / "texture/BIN/ETC/FIRST/3.img")
    lut = rgba(np.asarray(words, dtype="<u2").reshape(-1, 1))[:, 0]
    lut[:, 3] = np.asarray(words, dtype=bool) * 255
    pages = {i: lut[i * 16 :][sheet].tobytes() for i in range(16)}
    for row in font_sources(original):
        source = root / "originals" / row["pack"] / (row["id"] + ".png")
        with Image.open(source) as image:
            if not image.getbbox():
                continue
            w, h = image.size
            pixels = image.convert("RGBA").tobytes()
        slot = row["clut"] & 15
        page = pages[slot]
        lines = [pixels[i : i + w * 4] for i in range(0, len(pixels), w * 4)]
        line = max(range(h), key=lambda j: len(set(lines[j])))
        start = 0
        while (pos := page.find(lines[line], start)) != -1:
            start = pos + 1
            if pos % 4:
                continue
            y, x = divmod(pos // 4, 256)
            y -= line
            top = pos - line * 1024
            if (
                y >= 0
                and x + w <= 256
                and all(
                    page[top + i * 1024 : top + i * 1024 + 4 * w] == s
                    for i, s in enumerate(lines)
                )
            ):
                yield slot * 16, sheet[y : y + h, x : x + w], f"UI {x}, {y}"


def menu(catalog, root, words, original):
    pages = {
        key: icons.sheet(catalog / f"texture/BIN/ETC/{key}.img") for key in icons.PAGES
    }
    for icon in (*icons.icons(), *icons.EXTRAS):
        x, y, w, h = icon.rect
        yield (
            icon.palette * 16,
            pages[icon.source][y : y + h, x : x + w],
            f"{icon.kind.title()} {icon.icon} · {icon.name}".rstrip(" ·"),
        )

    yield from font_cells(root, catalog, words, original)


def portraits(catalog, prepared, slot, words):
    for row in prepared["textures"]:
        if row["kind"] != "portrait":
            continue
        x, y = row["clut"]
        if y != 480 + slot - 8 or words[x : x + 16] != row["clut_words"]:
            continue
        folder = catalog / "texture" / Path(row["source"]).with_suffix("")
        files = list(folder.glob(f"*.clut-{x}-{y}.png"))
        if len(files) != 1:
            continue
        grid = icons.sheet(folder / (files[0].name.split(".")[0] + ".img"))
        u, v, w, h = row["rect"]
        yield x, grid[v : v + h, u : u + w], f"Portrait {row['record']}"
        if "SHOP" in row["source"]:
            yield (
                x,
                grid[v + 5 : v + 45, u + 3 : u + 39],
                f"Shop portrait {row['record']}",
            )


def rendered(lut, indices, offset, upload):
    """Enhanced stores STP in A. The battle uploader marks indices, including black."""
    pixels = lut[indices]
    if upload:
        if upload not in (32, 64, 128, 256) or upload + offset > len(lut):
            raise ValueError("Invalid palette upload width")
        pixels[(indices > offset) & (indices < offset + upload), 3] = 255
    return pixels


def matches_for(lut, candidates, hashes):
    for offset, tile, name, *battle in candidates:
        h, w = tile.shape
        if not tile.size or offset < 0 or int(tile.max()) + offset >= len(lut):
            continue
        indices = tile.astype(np.int32) + offset
        for upload in (0, battle[0]) if battle and battle[0] else (0,):
            pixels = rendered(lut, indices, offset, upload)
            digest = hashlib.sha256(pixels.tobytes()).hexdigest()
            owner = hashes.get((w, h, digest))
            if owner and pixels.any():
                yield owner, offset, tile, name, upload


def bindings(record, candidates, hashes):
    """Require a dimensioned exact SHA-256 match to Enhanced's STP-bearing source."""
    lut = rgba(np.asarray(record["words"], dtype="<u2").reshape(-1, 1))[:, 0]
    matches = {}
    ambiguous = set()
    for owner, offset, tile, name, upload in matches_for(lut, candidates, hashes):
        key = owner["id"]
        encoded = tile.tobytes().hex()
        if key in matches and (matches[key]["offset"], matches[key]["indices"]) != (
            offset,
            encoded,
        ):
            ambiguous.add(key)
        if key in matches:
            # Several encounters may share an entire script and palette selector.
            # Keep each verified name even when the draw already has an owner.
            prior = matches[key]
            if not upload and name.startswith("Actor ") and prior["name"] != name:
                aliases = prior.setdefault("aliases", [])
                if name not in aliases:
                    aliases.append(name)
            continue
        matches[key] = {"key": key, "offset": offset, "indices": encoded, "name": name}
        if upload:
            matches[key].update(upload=upload, name=name + " · Battle STP")
    for key in ambiguous:
        matches.pop(key)
    return list(matches.values())


def representative(rows):
    # One high-diversity swatch preview per terrain bank. Keep all UI shapes.
    by_bank = {}
    for row in rows:
        score = len(set(bytes.fromhex(row["indices"])))
        offset = row["offset"], row.get("upload", 0)
        if offset not in by_bank or score > by_bank[offset][0]:
            by_bank[offset] = (score, row)
    return [row for _, row in by_bank.values()]


def character_cells(source, sheet):
    seen = set()
    for clip, tag in enumerate(sheet["animations"]):
        for step in range(tag["to"] - tag["from"] + 1):
            for cell, tile, upload in source.layer(None, clip, step, indexed=True):
                if cell.skipped:
                    continue
                key = tile.shape, tile.tobytes()
                if key not in seen:
                    seen.add(key)
                    yield (
                        0,
                        tile,
                        tag["name"],
                        upload if cell.battle is not None else 0,
                    )


def embedded(root, assets):
    if not (root / "characters.json").is_file():
        return
    catalog = character_packs.Catalog(root)
    metadata = {e["output"]: e for e in assets if e["type"] == "character-sprites"}
    verified = set()
    for folder, sheet in sorted(catalog.sheets.items()):
        if sheet["group"] == "Enemies":
            continue
        source, _, _ = character_packs.book(root, catalog, folder)
        hero = source.hero
        payload = (
            Path("character-sprites")
            / Path(hero["source"]).with_suffix("")
            / hero["payload"]
        ).as_posix()
        entry = metadata[payload]
        if payload not in verified:
            raw_bytes(catalog.t1 / "catalog", entry)
            verified.add(payload)
        if hero["palette"] != 0 or folder != f"{source.bank}-s{hero['section']}":
            raise ValueError(f"Unknown embedded palette selector in {folder}")
        slug = folder.replace("-", "_") + "_slot0"
        if not ID.fullmatch(slug):
            raise ValueError(f"Invalid palette folder {folder}")
        record = {
            "id": slug,
            "source": entry["source"],
            "slot": int(entry["slot"]),
            "group": entry["source"].split("/")[1],
            "character": sheet["character"],
            "sheet": folder,
            "section": hero["section"],
            "load": entry["load_arg"],
            "depth": 4,
            "words": source.palette_words.tolist(),
            "sha256": hashlib.sha256(source.palette_words.tobytes()).hexdigest(),
        }
        yield record, character_cells(source, sheet)


def sheet_links(record, rows, enemies_by_sheet):
    """Use only the actual source sheet or a bound encounter actor in its first archive."""
    samples = record["samples"]
    if "sheet" in record:
        if samples:
            yield record["sheet"], [record["id"], 0]
        return
    if record["load"] != "0x80035800":
        return
    names = []
    for folder, (scene, name) in enemies_by_sheet.items():
        actor = f"Actor {scene}"
        choices = [
            r for r in rows if r["name"] == actor or actor in r.get("aliases", ())
        ]
        if not choices:
            continue
        selected = max(choices, key=lambda r: len(set(bytes.fromhex(r["indices"]))))
        if selected not in samples:
            samples.append(selected)
        names.append(name)
        yield folder, [record["id"], samples.index(selected)]
    if names:
        record["character"] = ", ".join(dict.fromkeys(names))


def browser_index(output: Path, index: dict, *, source: bytes | None = None):
    """Export a compact swatch list and content-addressed, independently editable records."""
    folder = output / "records"
    folder.mkdir(parents=True, exist_ok=True)
    records = []
    for row in index["records"]:
        payload = json.dumps(row, separators=(",", ":"))
        digest = hashlib.sha256(payload.encode()).hexdigest()
        (folder / f"{digest}.json").write_bytes(payload.encode())
        summary = {
            k: v
            for k, v in row.items()
            if k not in ("words", "samples", "usage", "sha256")
        }
        colors = [word for word in row["words"] if word]
        strip = [colors[i * len(colors) // 12] for i in range(12)] if colors else []
        records.append(
            dict(summary, detail=digest, size=len(row["words"]), strip=strip)
        )
    raw = (
        source
        if source is not None
        else json.dumps(index, separators=(",", ":")).encode()
    )
    text = json.dumps(
        {
            **index,
            "records": records,
            "details": {},
            "sourceSha256": hashlib.sha256(raw).hexdigest(),
        },
        separators=(",", ":"),
    )
    (output / "swatches.json").write_text(text, encoding="utf-8")


def export(root, output, *, spell_draws=None):
    catalog = root / "work/t1-extracted/catalog"
    assets = sources(catalog)
    actors = enemies.assets(catalog)
    dimensions = enemies.sizes(catalog.parent / "disc/SLUS_004.22")
    prepared = json.loads((root / "work/t2-prepared/prepared.json").read_bytes())
    original = json.loads((root / "originals/textures.json").read_bytes())
    hashes = {(r["width"], r["height"], r["source_sha256"]): r for r in original}
    owners = {r["id"]: r for r in original}
    if spell_draws is None and (root / "work/spell-draws/index.json").is_file():
        spell_draws = root / "work/spell-draws"
    spell_rows = (
        spell_palettes.bindings(root, spell_draws, owners) if spell_draws else {}
    )
    spell_links = defaultdict(list)
    textures = {
        r["source"]: r
        for r in assets
        if r["type"] == "texture" and r["load_arg"] == "0x0a081000"
    }
    files = output / "files"
    private = output / "bindings"
    files.mkdir(parents=True)
    private.mkdir()
    records = []
    seen = set()
    shared = Counter()
    links = {}
    battles, encounters = battle_actors(root)

    def save(record, candidates):
        slug = record["id"]
        words = record["words"]
        if record["group"] == "BMAGIC":
            rows = spell_rows.get(
                (record["source"], record["slot"], record["sha256"]), []
            )
            lut = rgba(np.asarray(words, dtype="<u2").reshape(-1, 1))[:, 0]
            for row in rows:
                key_indices(row, lut, owners)
            if rows:
                record["depth"] = max(row["depth"] for row in rows)
            samples = spell_palettes.samples(record, rows, spell_links)
        else:
            rows = bindings(record, candidates, hashes)
            samples = (
                rows
                if record["depth"] == 4 and "sheet" not in record
                else representative(rows)
            )
        if rows:
            (private / f"{slug}.json.gz").write_bytes(
                gzip.compress(json.dumps(rows).encode(), mtime=0)
            )
        shared.update(row["key"] for row in rows)
        usage = Counter()
        for row in rows:
            usage.update({i + row["offset"] for i in bytes.fromhex(row["indices"])})
        record.update(
            matches=len(rows),
            samples=samples,
            usage={str(i): n for i, n in sorted(usage.items())},
        )
        links.update(sheet_links(record, rows, encounters[record["source"]]))
        for kind in TYPES:
            payload = encode(record, words, kind)
            if decode(record, payload, kind) != words:
                raise ValueError(f"Round trip failed for {slug}.{kind}")
            (files / f"{slug}.{kind}").write_bytes(payload)
        records.append(record)

    for entry in sorted((r for r in assets if r["type"] == "palette"), key=palette_id):
        slug = palette_id(entry)
        raw = raw_bytes(catalog, entry)
        if slug in seen or not raw or len(raw) % 32:
            raise ValueError(f"Duplicate ID or incomplete palette {slug}")
        seen.add(slug)
        words = np.frombuffer(raw, "<u2").tolist()
        group = entry["source"].split("/")[1]
        record = {
            "id": slug,
            "source": entry["source"],
            "slot": int(entry["slot"]),
            "group": group,
            "load": entry["load_arg"],
            "words": words,
            "sha256": entry["sha256"],
            "depth": 8 if len(words) >= 256 else 4,
        }
        candidates = ()
        if group.startswith("WORLD") and entry["load_arg"] == "0x80033e00":
            candidates = terrain(root, catalog, entry, textures[entry["source"]])
        elif group.startswith("WORLD") and entry["load_arg"] == "0x80035800":
            candidates = actor_cells(
                actors[entry["source"]], words, dimensions, battles[entry["source"]]
            )
        elif slug == "etc_first_slot8":
            candidates = menu(catalog, root, words, original)
            record["depth"] = 4
        elif slug in ("etc_first_slot9", "etc_first_slot10"):
            candidates = portraits(catalog, prepared, record["slot"], words)
            record["depth"] = 4
        save(record, candidates)
    if len(records) != len(prepared["palettes"]):
        raise ValueError("Palette count differs from T2 catalog")
    for record, candidates in embedded(root, assets):
        if record["id"] in seen:
            raise ValueError("Duplicate embedded palette")
        seen.add(record["id"])
        save(record, candidates)
    index = {
        "version": 1,
        "editions": {e: EDITION_INFO[e]["label"] for e in installed(root)},
        "matchedKeys": len(shared),
        "sharedKeys": sum(v > 1 for v in shared.values()),
        "records": records,
    }
    text = json.dumps(index, separators=(",", ":"))
    spell_text = json.dumps(spell_links, separators=(",", ":"), sort_keys=True)
    (output / "spells.json").write_text(spell_text)
    (output / "sheets.json").write_text(json.dumps(links, sort_keys=True))
    data = text.encode()
    (output / "index.json").write_bytes(data)
    browser_index(output, index, source=data)
    print(
        f"{len(records)} palettes · {sum(bool(r['matches']) for r in records)} mapped · {len(shared)} exact keys"
    )


def source_record(folder, slug):
    if not isinstance(slug, str) or not ID.fullmatch(slug):
        raise ValueError("Invalid palette ID")
    original = folder / f"files/{slug}.json"
    if not original.is_file():
        raise ValueError("Unknown palette")
    record = json.loads(original.read_bytes())
    raw = encode(record, record["words"], "clut")
    if record["id"] != slug or hashlib.sha256(raw).hexdigest() != record["sha256"]:
        raise ValueError("Palette provenance mismatch")
    return record


def key_indices(row, lookup, owners):
    key = row["key"]
    w, h = dimensions(key)
    indices = (
        np.frombuffer(bytes.fromhex(row["indices"]), np.uint8)
        .reshape(h, w)
        .astype(np.int32)
        + row["offset"]
    )
    if indices.min() < 0 or indices.max() >= len(lookup):
        raise ValueError("Out-of-range palette reference")
    if "spellSTP" in row:
        start = row["offset"]
        depth = row["depth"]
        flags = np.unpackbits(np.frombuffer(bytes.fromhex(row["spellSTP"]), np.uint8))
        if (
            depth not in (4, 8)
            or len(flags) != 1 << depth
            or start + len(flags) > len(lookup)
            or indices.max() >= start + len(flags)
        ):
            raise ValueError(f"Invalid spell bank for {key}")
        lookup = lookup.copy()
        lookup[start : start + len(flags), 3] = flags * 255
    data = rendered(lookup, indices, row["offset"], row.get("upload", 0)).tobytes()
    owner = owners.get(key)
    if not owner or hashlib.sha256(data).hexdigest() != owner["source_sha256"]:
        raise ValueError(f"Stale palette mapping for {key}")
    if key != capture_key(w, h, data):
        raise ValueError(f"Enhanced key mismatch for {key}")
    return indices


def build(root, request):
    """Build matching full owner overrides. Never write into a running edition."""
    if not isinstance(request, dict) or set(request) != {
        "id",
        "edition",
        "sha256",
        "words",
    }:
        raise ValueError("Expected id, edition, sha256 and words")
    folder = root / "palettes"
    slug = request["id"]
    source = source_record(folder, slug)
    edition = request["edition"]
    if request["sha256"] != source["sha256"] or edition not in installed(root):
        raise ValueError("Source digest or edition mismatch")
    old = source["words"]
    words = checked_words(request["words"], len(old))
    changes = [
        i
        for i, (before, after) in enumerate(zip(old, words, strict=True))
        if before != after
    ]
    if not changes:
        raise ValueError("No palette changes")
    if any((old[i] ^ words[i]) & 0x8000 or not old[i] or not words[i] for i in changes):
        raise ValueError(
            "Enhanced preserves STP and coverage. Export CLUT or JSON for edits to either flag."
        )
    binding = folder / f"bindings/{slug}.json.gz"
    if not binding.is_file():
        raise ValueError("No verified render keys for this palette")
    rows = json.loads(gzip.decompress(binding.read_bytes()))
    owners = {
        r["id"]: r for r in json.loads((root / "originals/textures.json").read_bytes())
    }
    base = root / "editions" / edition / "packs"
    original = rgba(np.asarray(old, dtype="<u2").reshape(-1, 1))[:, 0]
    delta = np.asarray([rgb(word) for word in words], np.int16) - original[:, :3]
    affected = {}
    for row in rows:
        key = row["key"]
        indices = key_indices(row, original, owners)
        used = np.intersect1d(indices, changes).tolist()
        if used:
            pack = owners[key]["pack"].replace("faithful-", edition + "-", 1)
            if not re.fullmatch(r"[a-z0-9-]+", pack):
                raise ValueError("Invalid archive ID")
            affected.setdefault(pack, {})[key] = (indices, used)
    if not affected:
        raise ValueError("No verified render uses the edited indices")
    manifest = {"id": slug, "edition": edition, "changes": changes, "packs": {}}
    with tempfile.TemporaryDirectory() as work:
        edits = Path(work) / "edits"
        edits.mkdir()
        for pack, keys in affected.items():
            with ZipFile(resolve_pack(base, pack)) as archive:
                for key, (indices, _) in keys.items():
                    # Carry the signed source color change into each detailed 4× block.
                    # Never match colors by RGB proximity or touch unrelated slots.
                    with Image.open(
                        BytesIO(archive.read(f"media/render/{key}.png"))
                    ) as image:
                        rgb4 = np.asarray(image.convert("RGB"), np.int16)
                    change = delta[indices].repeat(4, axis=0).repeat(4, axis=1)
                    if rgb4.shape != change.shape:
                        raise ValueError(f"Incorrect source image geometry for {key}")
                    Image.fromarray((rgb4 + change).clip(0, 255).astype(np.uint8)).save(
                        edits / f"{key}.png"
                    )
            manifest["packs"][pack] = {k: v[1] for k, v in keys.items()}
        out = Path(work) / "packs"
        cook(base, edits, out, optimize=True, changed_only=True)
        records = json.loads((out / "catalog.json").read_text())["packs"]
        if {Path(r["file"]).stem for r in records} != set(affected):
            raise ValueError("Palette ownership changed, rebuild the index")
        for record in records:
            verify_pack(out / record["file"], record)
        entries = {"packs/" + p.name: p.read_bytes() for p in out.iterdir()}
    entries["receipt.json"] = json.dumps(manifest, indent=2).encode()
    entries[f"{slug}.json"] = encode(source, words, "json")
    entries[f"{slug}.clut"] = encode(source, words, "clut")
    command = (
        "python -m studio.launch --edition "
        + edition
        + " "
        + " ".join(f"--override packs/{name}.zip" for name in sorted(affected))
    )
    entries["README.txt"] = (
        "Extract this ZIP. Load each pack ZIP as a replacement for the same edition and filename.\n"
        "The ZIP contains changed owner archives only. Keep the matching base edition.\n"
        "Render keys can appear in more than one scene. See receipt.json for the exact keys and slots.\n"
        "The renderer retains original coverage and STP. The raw palette is for editing only.\n"
        "From mods, substitute the extracted paths in this launch command.\n"
        + command
        + "\n"
    ).encode()
    result = BytesIO()
    write_pack(result, entries)
    return result.getvalue()


def convert(root, slug, path):
    record = source_record(root / "palettes", slug)
    kind = path.suffix.removeprefix(".").lower()
    return record, decode(record, path.read_bytes(), kind)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="action", required=True)
    for name in ("export", "convert", "cook"):
        cmd = commands.add_parser(name)
        cmd.add_argument("root", type=Path)
        if name == "export":
            cmd.add_argument(
                "--spell-draws",
                type=Path,
                help="Verified studio.rendering.spell_draws folder",
            )
        else:
            cmd.add_argument("id")
            cmd.add_argument("input", type=Path)
        cmd.add_argument("output", type=Path)
        if name == "cook":
            cmd.add_argument("--edition", default="faithful")
    args = parser.parse_args()
    if args.output.exists():
        parser.error("Choose a fresh destination")
    if args.action == "export":
        export(args.root, args.output, spell_draws=args.spell_draws)
        return
    record, words = convert(args.root, args.id, args.input)
    if args.action == "cook":
        content = build(
            args.root,
            {
                "id": args.id,
                "edition": args.edition,
                "sha256": record["sha256"],
                "words": words,
            },
        )
    else:
        content = encode(record, words, args.output.suffix.removeprefix(".").lower())
    with args.output.open("xb") as file:
        file.write(content)


if __name__ == "__main__":
    main()
