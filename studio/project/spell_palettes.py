"""Recover indexed BMAGIC draws from verified captures, without guessing by color."""

import hashlib
import json
import re
from collections import defaultdict

import numpy as np

from terrain_faithful import rgba

from ..rendering import spell_survey, spells
from ..sources import dimensions, load_sources


def placement(indices, owner, raw, lut, ref):
    """Prove the reported origin and reject alternative index or upload maps."""
    h, w = raw.shape[:2]
    u, v = ref["exampleUV"]
    if min(u, v) < 0 or u + w > indices.shape[1] or v + h > len(indices):
        return None
    tile = indices[v : v + h, u : u + w]
    slots = owner[v : v + h, u : u + w]
    if len(ref["slots"]) != 1 or not np.all(slots == ref["slots"][0] + 1):
        return None
    original = lut[tile]
    if not np.array_equal(original[:, :, :3], raw[:, :, :3]):
        return None
    # The editor previews the visibility of the archived CLUT. If battle code
    # changes a transparent word to STP black or back, it cannot show that edit.
    if not np.array_equal(original.any(axis=2), raw.any(axis=2)):
        return None
    line = int(np.count_nonzero(raw[:, :, :3], axis=(1, 2)).argmax())
    needle = raw[line, :, :3].tobytes()
    rgb = lut[indices, :3]
    haystack = rgb.tobytes()
    pos = -1
    while (pos := haystack.find(needle, pos + 1)) >= 0:
        if pos % 3:
            continue
        row, x = divmod(pos // 3, indices.shape[1])
        y = row - line
        if y < 0 or (x, y) == (u, v):
            continue
        if not np.array_equal(rgb[y : y + h, x : x + w], raw[:, :, :3]):
            continue
        if not owner[y : y + h, x : x + w].all():
            continue
        if not np.array_equal(
            tile, indices[y : y + h, x : x + w]
        ) or not np.array_equal(slots, owner[y : y + h, x : x + w]):
            return None
    return tile


def window(page, owner, base, depth):
    """Unpack the final VRAM upload contents inside this draw's 256 texel page."""
    count = 16 // depth
    left = base - 832
    words = page[:, left : left + 256 // count]
    bits = np.arange(0, 16, depth, dtype=np.uint16)
    unpacked = (words[:, :, None] >> bits) & ((1 << depth) - 1)
    indices = unpacked.reshape(len(page), -1).astype(np.uint8)
    return indices, owner[:, left : left + words.shape[1]].repeat(count, axis=1)


def capture(key, data, ref, page, owner, palette, cast):
    w, h = dimensions(key)
    base, y = ref["page_x"], ref["page_y"]
    if base not in (832, 896) or y != 256 or ref["bpp"] not in (0, 1):
        return None
    depth = 4 << ref["bpp"]
    offset = 16 * (ref["clut"] & 63)
    count = 1 << depth
    if offset + count > len(palette):
        return None
    raw = np.frombuffer(data, np.uint8).reshape(h, w, 4)
    if not raw[:, :, :3].any():
        return None
    lut = palette[offset : offset + count]
    tile = placement(*window(page, owner, base, depth), raw, lut, ref)
    if tile is None:
        return None
    # Derive the effective STP flags per index. Prove the result pixel by
    # pixel instead of assuming every spell uses the character upload rule.
    flags = lut[:, 3].copy()
    flags[tile] = raw[:, :, 3]
    if not np.array_equal(flags[tile], raw[:, :, 3]) or (flags % 255).any():
        return None
    slot = ref["slots"][0]
    row = {
        "key": key,
        "indices": tile.tobytes().hex(),
        "offset": offset,
        "name": f"{cast['name']} #{cast['id']:03} · Slot {slot} · CLUT {offset}",
        "casts": [cast["id"]],
        "slot": slot,
        "depth": depth,
        "page": [base, y],
        "uv": ref["exampleUV"],
    }
    if not np.array_equal(flags, lut[:, 3]):
        row["spellSTP"] = np.packbits(flags).tobytes().hex()
    return row


def bindings(root, folder, owners):
    """Return exact matches by archive and palette slot, limited to installed keys."""
    index = json.loads((folder / "index.json").read_bytes())
    if index.get("version") != 1:
        raise ValueError("Unsupported spell draw index")
    paths = None
    result = defaultdict(dict)
    for cast in index["casts"]:
        if not cast["draws"]:
            continue
        source = cast["archive"]
        if not re.fullmatch(r"BIN/BMAGIC/[A-Z0-9_]+\.EMI", source):
            raise ValueError("Unexpected spell archive")
        archive = root / "work/t1-extracted/disc" / source
        if hashlib.sha256(archive.read_bytes()).hexdigest() != cast["archiveSha256"]:
            raise ValueError(f"Stale spell archive {source}")
        slots = list(spells.entries(archive))
        page, owner = spell_survey.page_layout(slots)
        palettes = {
            spells.PALETTES[e.address]: e for e in slots if e.address in spells.PALETTES
        }
        for key, ref in cast["draws"].items():
            if key not in owners:
                continue
            dimensions(key)
            entry = palettes.get(ref["clut"] >> 6)
            if (
                not entry
                or entry.kind != 0
                or entry.slot != ref["paletteSlot"]
                or len(entry.data) != 512
            ):
                continue
            group = result[source, entry.slot, hashlib.sha256(entry.data).hexdigest()]
            path = folder / "spells" / (key + ".bin")
            if not path.is_file():
                if paths is None:
                    paths = load_sources(root / "sources.json")
                path = paths[key]
            data = path.read_bytes()
            digest = hashlib.sha256(data).hexdigest()
            if (
                digest != owners[key]["source_sha256"]
                or digest != index["draws"][key]["sha256"]
            ):
                raise ValueError(f"Stale spell draw {key}")
            lut = rgba(np.frombuffer(entry.data, "<u2").reshape(-1, 1))[:, 0]
            row = capture(key, data, ref, page, owner, lut, cast)
            if key not in group:
                group[key] = row
            elif (
                row
                and group[key]
                and all(
                    row[k] == group[key][k]
                    for k in ("slot", "depth", "offset", "indices", "page", "uv")
                )
            ):
                group[key]["casts"].append(cast["id"])
                group[key].setdefault("castNames", {})[cast["id"]] = row["name"]
            else:
                group[key] = None
    return {k: [row for row in group.values() if row] for k, group in result.items()}


def samples(record, rows, links):
    """A representative indexed tile per actual cast, texture upload and bank."""
    best = {}
    for row in rows:
        score = len(set(bytes.fromhex(row["indices"])))
        for ability in row["casts"]:
            key = ability, row["slot"], row["depth"], row["offset"]
            if key not in best or score > best[key][0]:
                best[key] = score, row
    examples = []
    for (ability, slot, depth, offset), (_, row) in best.items():
        # Multiple actions may use the same tile but have different names.
        sample = len(examples)
        name = row.get("castNames", {}).get(ability, row["name"])
        examples.append({**row, "name": name})
        first = next(
            offset + i
            for i in bytes.fromhex(row["indices"])
            if record["words"][offset + i]
        )
        links[str(ability)].append(
            {
                "id": record["id"],
                "slot": slot,
                "depth": depth,
                "clut": [offset, spells.PALETTES[int(record["load"], 16)]],
                "sample": sample,
                "index": first,
                "page": row["page"],
                "uv": row["uv"],
            }
        )
    return examples
