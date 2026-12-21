"""Catalog US ability dispatch and preview the original BMAGIC texture uploads."""

import argparse
import hashlib
import json
import struct
from collections import defaultdict
from pathlib import Path
from typing import NamedTuple

import numpy as np
from PIL import Image

from terrain_faithful import rgba

from ..paths import STUDIO_DIR

# The USA battle overlay at BATTLE.EMI slot 15 selects a callback and archive
# through g_BattleActionSelection and g_BattleSelections, never by spell number.
ACTION_TABLE = 0x800B6510
SELECTIONS = 0x800B65F8
FIRST_MAGIC = 290
NO_ARCHIVE = 0xFFFF
PALETTES = {0x80036C00: 506, 0x80033C00: 482}


class Entry(NamedTuple):
    slot: int
    kind: int
    address: int
    data: bytes


def entries(path):
    raw = path.read_bytes()
    if len(raw) < 2048 or raw[8:16] != b"MATH_TBL" or not 1 <= raw[0] <= 127:
        raise ValueError(f"Invalid EMI header in {path}")
    offset = 2048
    for slot in range(raw[0]):
        size, address, kind = struct.unpack_from("<II4xH", raw, 16 * (slot + 1))
        if offset + size > len(raw):
            raise ValueError(f"Truncated {path} slot {slot}")
        yield Entry(slot, kind, address, raw[offset : offset + size])
        offset += (size + 2047) // 2048 * 2048


def dispatch(overlay, abilities):
    actions = ACTION_TABLE - overlay.address
    table = SELECTIONS - overlay.address
    if actions < 0 or table + 151 * 8 > len(overlay.data) or len(abilities) != 228:
        raise ValueError("Expected USA battle action tables and 228 ability rows")
    selectors = overlay.data[actions:table]
    if selectors[:4] != bytes([0, 1, 42, 3]) or max(selectors[:228]) >= 151:
        raise ValueError("Unrecognized battle selection table")
    groups = defaultdict(list)
    for i, ability in enumerate(abilities):
        selection = selectors[i]
        archive = struct.unpack_from("<H", overlay.data, table + selection * 8)[0]
        if archive != NO_ARCHIVE and not FIRST_MAGIC <= archive < FIRST_MAGIC + 144:
            raise ValueError(f"Unexpected archive for ability {i}")
        groups[archive].append(
            {"id": i, "name": ability["name"], "selection": selection}
        )
    return groups


def pixels(upload):
    # EMI_LoadToVRAM places each 2048-byte sector as 32 words × 32 rows.
    columns = upload.address >> 8 & 63
    if columns not in (2, 4) or not upload.data or len(upload.data) % (columns * 2048):
        raise ValueError(f"Invalid BMAGIC strip at slot {upload.slot}")
    tiles = np.frombuffer(upload.data, np.uint8).reshape(-1, columns, 32, 64)
    rows = tiles.transpose(0, 2, 1, 3).reshape(-1, columns * 64)
    # Display a 256-pixel-wide source sheet. Code may reinterpret smaller
    # regions at another depth or animate the palette at runtime.
    if columns == 2:
        return np.stack((rows & 15, rows >> 4), axis=2).reshape(len(rows), 256)
    return rows


def save_view(path, indices, colors):
    words = colors[indices]
    bitmap = rgba(words)
    # A half-alpha preview for STP matches the prepared texture exporter.
    bitmap[:, :, 3] = np.where(words == 0, 0, np.where(words & 0x8000, 128, 255))
    Image.fromarray(bitmap).save(path)


def texture(upload, palette, output):
    if len(palette.data) != 512:
        raise ValueError("Expected a complete 256-color effect palette")
    indices = pixels(upload)
    colors = np.frombuffer(palette.data, "<u2")
    depth = 2 * (upload.address >> 8 & 63)
    source = hashlib.sha256(upload.data).hexdigest()
    digest = hashlib.sha256(bytes([depth]) + upload.data + palette.data).hexdigest()
    folder = output / "textures" / digest
    folder.mkdir(exist_ok=True, parents=True)
    views = []
    for i, row in enumerate(colors.reshape(-1, 1 << depth)):
        if not i or len(set(row)) > 1:
            path = folder / f"palette-{i:02}.png"
            save_view(path, indices, row)
            views.append(
                {
                    "path": path.relative_to(output).as_posix(),
                    "clut": [i * 16, PALETTES[palette.address]],
                    "depth": depth,
                    "palette_slot": palette.slot,
                }
            )
    return {
        "slot": upload.slot,
        "palette_slot": palette.slot,
        "source_sha256": source,
        "group": digest,
        "position": [
            (upload.address >> 24 & 63) * 32,
            (upload.address >> 16 & 31) * 32,
        ],
        "depth": depth,
        "path": views[0]["path"],
        "views": views,
    }


def effect(path, abilities, output):
    textures = []
    pending = []
    scripts = []
    cues = []
    for entry in entries(path):
        if entry.kind == 3:
            pending.append(entry)
        elif entry.kind == 0 and entry.address in PALETTES:
            textures.extend(texture(src, entry, output) for src in pending)
            pending.clear()
        elif entry.kind == 0 and entry.address == 0x800C3800:
            scripts.append(
                {"slot": entry.slot, "sha256": hashlib.sha256(entry.data).hexdigest()}
            )
        elif entry.kind == 8:
            cues.extend(
                record.hex() for (record,) in struct.iter_unpack("4s", entry.data)
            )
    if pending:
        raise ValueError(f"No palette for {path.name} texture upload")
    return {
        "archive": f"BIN/BMAGIC/{path.name}",
        "abilities": abilities,
        "textures": textures,
        "scripts": scripts,
        "audio_cues": cues,
    }


def prepared_views(project, effects, output):
    # A 4-bit view into an 8-bit upload can use a separate palette. Only
    # export that interpretation when the prepared project references it.
    manifest = project / "work/t2-prepared/prepared.json"
    if not manifest.exists():
        return
    by_slot = {
        (e["archive"], str(t["slot"])): t for e in effects for t in e["textures"]
    }
    for page in json.loads(manifest.read_text())["textures"]:
        key = page.get("source"), str(page.get("slot"))
        texture = by_slot.get(key)
        if not texture or texture["position"] != page.get("page"):
            continue
        if texture["depth"] == page.get("depth"):
            for view in texture["views"]:
                if page["clut"] == view["clut"]:
                    texture["path"] = view["path"]
                    by_slot.pop(key)
                    break
        elif texture["depth"] == 8 and page.get("depth") == 4:
            slots = list(entries(project / "work/t1-extracted/disc" / key[0]))
            x, y = page["clut"]
            palette = next((e for e in slots if PALETTES.get(e.address) == y), None)
            if not palette or x not in range(0, 256, 16):
                continue
            left = pixels(slots[texture["slot"]])[:, :128]
            indices = np.stack((left & 15, left >> 4), axis=2).reshape(len(left), 256)
            colors = np.frombuffer(palette.data, "<u2")[x : x + 16]
            digest = hashlib.sha256(colors.tobytes()).hexdigest()
            path = output / "textures" / texture["group"] / f"4bit-{digest}.png"
            save_view(path, indices, colors)
            texture["views"].append(
                {
                    "path": path.relative_to(output).as_posix(),
                    "clut": [x, y],
                    "depth": 4,
                    "palette_slot": palette.slot,
                }
            )


def sampled_pixels(indices, colors, sample):
    """Show the UV bounds submitted by the game before shading and blending."""
    height, width = indices.shape
    mask = np.zeros_like(indices, dtype=bool)
    for x, y, w, h in sample["regions"]:
        if x < 0 or y < 0 or w <= 0 or h <= 0 or x + w > width or y + h > height:
            raise ValueError("Spell UV rectangle outside its upload")
        mask[y : y + h, x : x + w] = True
    # Battle code edits the STP bit. A zero word is transparent on the GPU,
    # whereas 0x8000 is black and participates in the primitive's blend mode.
    words = colors.copy()
    for flag, value in (("clear", 0), ("black", 0x8000)):
        for i in sample.get(flag, []):
            if not 0 <= i < len(words) or words[i] & 0x7FFF:
                raise ValueError("Invalid spell transparency override")
            words[i] = value
    values = words[indices]
    mask &= values != 0
    if all(blend in ("add", "subtract", "quarter") for blend in sample["blend"]):
        mask &= values != 0x8000
    if not mask.any():
        raise ValueError("Empty spell UV preview")
    bitmap = rgba(values)
    bitmap[:, :, 3] = 255
    bitmap[~mask] = 0
    return bitmap


def sampled_views(path, effect, evidence, output):
    """Bind the USA draw survey to exact archives, preserving every raw view."""
    if (
        not evidence
        or hashlib.sha256(path.read_bytes()).hexdigest() != evidence["sha256"]
    ):
        return
    slots = list(entries(path))
    textures = {t["slot"]: t for t in effect["textures"]}
    effect["audit"] = {"cast": evidence["cast"], "samples": len(evidence["samples"])}
    for sample in evidence["samples"]:
        slot = sample["slot"]
        page = textures.get(slot)
        if not page:
            raise ValueError(f"{path.name} has no texture in sampled slot {slot}")
        candidates = [
            v
            for v in page["views"]
            if "observed" not in v
            and v["depth"] == page["depth"]
            and v["clut"] == sample["clut"]
        ]
        if len(candidates) != 1:
            raise ValueError(f"No unique raw palette for {path.name} slot {slot}")
        raw = candidates[0]
        palette = slots[raw["palette_slot"]]
        x, _ = raw["clut"]
        colors = np.frombuffer(palette.data, "<u2")[x : x + (1 << raw["depth"])]
        bitmap = sampled_pixels(pixels(slots[slot]), colors, sample)
        digest = hashlib.sha256(bitmap.tobytes()).hexdigest()
        filename = f"{raw['depth']}bit-{digest}.png"
        target = Path(raw["path"]).with_name(filename)
        Image.fromarray(bitmap).save(output / target)
        view = {
            **raw,
            "path": target.as_posix(),
            "source": raw["path"],
            "observed": {
                key: sample[key] for key in ("ticks", "draws", "blend", "regions")
            },
        }
        page["views"].append(view)
        page.setdefault("preview", view["path"])


def build(project, abilities, output):
    disc = project / "work/t1-extracted/disc/BIN"
    magic = sorted((disc / "BMAGIC").glob("*.EMI"))
    if len(magic) != 144 or magic[3].stem != "MAGIC001" or magic[-1].stem != "MAGIC227":
        raise ValueError("Expected the complete USA BMAGIC directory")
    overlay = list(entries(disc / "BATTLE/BATTLE.EMI"))[15]
    groups = dispatch(overlay, abilities)
    effects = [
        effect(path, groups[i], output) for i, path in enumerate(magic, FIRST_MAGIC)
    ]
    prepared_views(project, effects, output)
    evidence = json.loads((STUDIO_DIR / "spell_regions.json").read_text())
    for path, row in zip(magic, effects, strict=True):
        sampled_views(path, row, evidence.get(path.name), output)
    return {"version": 1, "effects": effects, "unassigned": groups[NO_ARCHIVE]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("project", type=Path)
    parser.add_argument("abilities", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    result = build(args.project, json.loads(args.abilities.read_text()), args.output)
    (args.output / "index.json").write_text(
        json.dumps(result, ensure_ascii=False, indent=2) + "\n"
    )


if __name__ == "__main__":
    main()
