"""Render USA encounter actors into an independent, editable sprite project.

Battle_InitEnemy selects Enemy.scene_id (+0x16) from the area's actor table.
The actor supplies VRAM placement and a script section (Actor_BeginScript).
This mirrors bof3-formats formation.rs and sprite/draw.rs. BENEMY is audio.
Scripted fights use type 7 overlay spawns and two explicit engine callbacks.

Run python -m studio enemies WORK/t1-extracted OUT in mods. Use a fresh OUT
for the partial work/t2-prepared and frames trees. The prepared sprite paths
are absolute. Rebase them when merging, include enemies.json, and regenerate
characters.json with studio.actors.characters. Keep enemy-sources.json for origin
slots, actor definitions, content hashes and unmapped encounters. One sheet
per enemy ID and visual variant preserves palette swaps and stream timing.

The renderer reconstructs base sprites, without combat effects or palette
cycles. Myria includes a composite stance plus the individual layer clips.
"""

import argparse
import hashlib
import json
import struct
from collections import Counter, defaultdict
from math import ceil, isqrt
from pathlib import Path

import numpy as np
from PIL import Image

from ..frames import process_sheet

# Battle_RequestFacingScript indexes g_BattleDesertScript by action and side.
MOTIONS = ("Idle", "Action", "Recoil", "Ability")


def sizes(executable):
    data = executable.read_bytes()
    if not data.startswith(b"PS-X EXE"):
        raise ValueError(f"Invalid executable {executable}")
    base = struct.unpack_from("<I", data, 0x18)[0]
    table = 0x800 + 0x8017F53C - base
    return [struct.unpack_from("BB", data, table + 2 * i) for i in range(16)]


def animation(raw, dimensions):
    """Decode one Actor_SeekScript record including the terminal loop target."""
    count, n = struct.unpack_from("BB", raw)
    table = 2 + 2 * n
    offsets = struct.unpack_from(f"<{count}H", raw, table)
    frames = []
    for offset in offsets:
        start = table + offset
        cells = []
        for i in range(raw[start]):
            shape, x, y, u, v = struct.unpack_from("BbbBB", raw, start + 1 + 5 * i)
            w, h = dimensions[shape & 15]
            cells.append((x, y, u, v, w, h, bool(shape & 128)))
        frames.append(cells)
    steps = []
    loop = 0
    for delay, index in struct.iter_unpack("BB", raw[2:table]):
        if delay >= 128:
            if index >= len(steps):
                raise ValueError("Invalid animation jump")
            loop = index
            break
        if index >= len(frames):
            raise ValueError("Invalid animation frame")
        steps.append((index, round((delay or 256) * 1001 / 30)))
    if not steps:
        raise ValueError("Empty enemy animation")
    return frames, steps, loop


def page_indices(path):
    # 0x0e001000 begins at VRAM word 448. Sixteen 32-word chunks per row.
    raw = np.fromfile(path, dtype=np.uint8)
    return raw.reshape(8, 16, 32, 64).transpose(0, 2, 1, 3).reshape(256, 1024)


def lookup(indices, palette, actor):
    """Build the actor's 256×256 UV view and preserve RGB555 STP as alpha 128."""
    mode = actor["texture_mode"]
    if mode not in (1, 2, 3, 4) or actor["texture_page"] not in (7, 9, 11, 13):
        raise ValueError(f"Unexpected encounter placement {actor}")
    x = (actor["texture_page"] - 7) * 128
    uv = np.roll(indices[:, x : x + 256], -actor["texture_v"], axis=0)
    # Area_BuildClut modes 1–4 store 256/32/64/128 colors per selector.
    stride = (0, 256, 32, 64, 128)[mode]
    start = (actor["clut_select"] & 255) * stride - 4096
    if start < 0 or start + stride > len(palette):
        raise ValueError("Missing encounter CLUT")
    # Selector spacing is not an index mask. The GPU adds an 8-bit index
    # horizontally, without wrapping to the next 256-word palette arena row.
    colors = np.zeros(256, dtype=np.uint16)
    width = min(256 - start % 256, len(palette) - start)
    colors[:width] = palette[start : start + width]
    rgb = (colors[:, None] >> np.array([0, 5, 10], dtype=np.uint16)) & 31
    alpha = np.where(colors == 0, 0, np.where(colors & 0x8000, 128, 255))
    rgba = np.column_stack(((rgb << 3) | (rgb >> 2), alpha)).astype("uint8")
    return uv, rgba


def bounds(animations):
    cells = [cell for frames, _, _ in animations for frame in frames for cell in frame]
    left = min(c[0] for c in cells)
    top = min(c[1] for c in cells)
    return (
        left,
        top,
        max(c[0] + c[4] for c in cells) - left,
        max(c[1] + c[5] for c in cells) - top,
    )


def draw(cells, atlas, rect):
    indices, colors = atlas
    left, top, width, height = rect
    pixels = np.zeros((height, width, 4), dtype=np.uint8)
    for x, y, u, v, w, h, flip in cells:
        tx = indices[np.ix_(np.arange(v, v + h) % 256, np.arange(u, u + w) % 256)]
        if flip:
            tx = tx[:, ::-1]
        source = colors[tx]
        target = pixels[y - top : y - top + h, x - left : x - left + w]
        # Sprite cells use last nontransparent texel wins, including STP words.
        np.copyto(target, source, where=source[:, :, 3:] != 0)
    return Image.fromarray(pixels)


def assets(catalog):
    result = defaultdict(dict)
    with (catalog / "assets.jsonl").open() as stream:
        for line in stream:
            row = json.loads(line)
            if (
                row["source"].startswith("BIN/WORLD")
                and row["role"] == "raw"
                and row["type"] != "text"
            ):
                result[row["source"]][row["load_arg"]] = catalog / row["output"]
    return result


def battle_entries(overlay, actors):
    """Locate type 7 setup records in USA area overlays, across conditional branches.

    Actor_SpawnBattleEntry takes a big-endian scene id and an entry number.
    Battle_AddEnemy finds the actor by *formation slot*, not enemy index.
    Require all the retail spawn constraints to exclude code and other data.
    """
    ids = {actor["id"] for actor in actors}
    found = defaultdict(list)
    for i in range(len(overlay) - 16):
        if overlay[i] >> 4 != 7:
            continue
        row = overlay[i : i + 17]
        scene = int.from_bytes(row[1:3], "big")
        if (
            scene in ids
            and row[3:5] in (b"\x01\x01", b"\x03\x03")
            and row[5] in (0, 1, 5)
            and row[7] in (0, 1, 5)
            and row[9:12] in (b"\x04\x02\x00", b"\x04\x01\x00", b"\x06\x00\x00")
            and row[16] < 8
        ):
            found[row[16]].append((scene, i))
    return found


def enemy_record(block, index):
    start = 0x48 + index * 0x88
    if index < 0 or start + 0x88 > len(block):
        raise ValueError(f"Truncated enemy record {index}")
    return block[start : start + 0x88]


def encounter_rows(source, files):
    path = files["0x800e4000"]
    data = json.loads(path.with_suffix(".json").read_text())
    block = path.read_bytes()
    actors = json.loads(files["0x800e3800"].with_suffix(".json").read_text())
    entries = None
    for i, enemy in enumerate(data["enemies"]):
        slots = [
            [j, k]
            for j, line in enumerate(data["encounters"])
            for k, index in enumerate(line["enemies"])
            if i == index
        ]
        if not slots:
            continue
        record = enemy_record(block, i)
        scene = struct.unpack_from("<H", record, 0x16)[0]
        origin = {"archive": source, "index": i, "scene": scene, "slots": slots}
        if scene == 0xFFFF:
            if entries is None:
                entries = battle_entries(files["0x801f2c00"].read_bytes(), actors)
            candidates = [entries[slot] for _, slot in slots]
            # Boss_InitAmmoniteScript reloads alternate stats onto the same actors.
            if source.endswith("/AREA134.EMI") and enemy["enemy_id"] == 150:
                candidates = [entries[0], entries[1]]
                origin["callback"] = "Boss_InitAmmoniteScript"
            # Garr is assigned a battle entry by code, without a type 7 spawn.
            if source.endswith("/AREA085.EMI") and enemy["enemy_id"] == 1125:
                scene = 0x184
                origin["callback"] = "Area_AngelTowerGarrFightSelectScript"
            ids = {number for matches in candidates for number, _ in matches}
            if all(candidates) and len(ids) == 1:
                scene = ids.pop()
                origin["setupOffsets"] = sorted(
                    {offset for matches in candidates for _, offset in matches}
                )
        actor = next((a for a in actors if a["id"] == scene), None)
        yield enemy["enemy_id"], enemy["name"], origin, actor, record


def render(section, atlas, dimensions):
    clips = [animation(bytes.fromhex(r), dimensions) for r in section["records"]]
    rect = bounds(clips)
    rows = []
    tags = []
    for i, (frames, steps, loop) in enumerate(clips):
        slots = [slot for slot, index in enumerate(section["slots"]) if index == i]
        slot = slots[0]
        name = (
            f"{MOTIONS[slot // 2]} · {'AB'[slot % 2]}"
            if slot < 8
            else f"Animation {slot:02}"
        )
        start = len(rows)
        poses = [draw(frame, atlas, rect) for frame in frames]
        for index, duration in steps:
            image = poses[index]
            rows.append((image, duration, index))
        tags.append(
            {
                "name": name,
                "from": start,
                "to": len(rows) - 1,
                "direction": "forward",
                "loopFrom": start + loop,
                "slots": slots,
            }
        )
    return fingerprint(rect, tags, rows), rect, rows, tags, len(clips[0][0])


def fingerprint(rect, tags, rows):
    digest = hashlib.sha256()
    for image, _, _ in rows:
        digest.update(image.tobytes())
    digest.update(
        json.dumps([rect, tags, [duration for _, duration, _ in rows]]).encode()
    )
    return digest.hexdigest()


def myria(sections, actors, page, palette, dimensions):
    """Assemble Boss055's synchronized stance, then expose all editable layers.

    The engine also creates transient overlays and applies palette cycling.
    Preserve those motions separately instead of guessing event timing.
    """
    sources = []
    # Boss_InitLowerLayer, Boss_InitUpperLayer, Boss_InitCoreLayer,
    # Boss_InitStrikeOverlay, g_BossEffectOffsets. Core shares the upper page.
    for scene, label in ((781, "Lower"), (780, "Upper / core"), (792, "Overlay")):
        actor = next(a for a in actors if a["id"] == scene)
        section = sections[actor["script_section"]]
        atlas = lookup(page, palette, actor)
        for i, record in enumerate(section["records"]):
            frames, steps, loop = animation(bytes.fromhex(record), dimensions)
            slots = [slot for slot, index in enumerate(section["slots"]) if index == i]
            sources.append((scene, label, slots, atlas, frames, steps, loop))

    layers = []
    for scene, slot, dx, dy in ((781, 0, -47, 41), (780, 1, -60, -73), (780, 0, 0, 0)):
        _, _, _, atlas, frames, steps, _ = next(
            row for row in sources if scene == row[0] and slot in row[2]
        )
        shifted = [
            [(x + dx, y + dy, *cell) for x, y, *cell in frame] for frame in frames
        ]
        layers.append((atlas, shifted, steps))
    rect = bounds(
        [(poses, [], 0) for _, poses, _ in layers] + [(s[4], [], 0) for s in sources]
    )
    rows = []
    for i, (_, duration) in enumerate(layers[0][2]):
        image = Image.new("RGBA", rect[2:])
        for atlas, poses, steps in layers:
            idx, delay = steps[i]
            if duration != delay:
                raise ValueError("Myria stance layers out of sync")
            image.alpha_composite(draw(poses[idx], atlas, rect))
        rows.append((image, duration, i))
    tags = [
        {
            "name": "Idle · composite",
            "from": 0,
            "to": len(rows) - 1,
            "direction": "forward",
            "loopFrom": 0,
            "slots": [0],
        }
    ]
    for scene, label, slots, atlas, frames, steps, loop in sources:
        start = len(rows)
        poses = [draw(pose, atlas, rect) for pose in frames]
        rows.extend((poses[index], delay, index) for index, delay in steps)
        tags.append(
            {
                "name": f"{label} · {slots[0]:02}",
                "from": start,
                "to": len(rows) - 1,
                "direction": "forward",
                "loopFrom": start + loop,
                "slots": slots,
                "scene": scene,
            }
        )
    return fingerprint(rect, tags, rows), rect, rows, tags, len(sources[0][4])


def write_json(path, value):
    path.write_text(
        json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )


def export_sheet(root, bank, archive, rect, rows, tags):
    folder = root / "work/t2-prepared/sprites" / bank
    frames = folder / "s0_frames"
    frames.mkdir(parents=True)
    left, top, w, h = rect
    columns = isqrt(len(rows) - 1) + 1
    atlas = Image.new("RGBA", (columns * w, ceil(len(rows) / columns) * h))
    records = []
    for i, (image, duration, index) in enumerate(rows):
        x, y = i % columns * w, i // columns * h
        image.save(frames / f"{i:04}.png", compress_level=2)
        atlas.paste(image, (x, y))
        records.append(
            {
                "filename": f"{bank} step {i}",
                "frame": {"x": x, "y": y, "w": w, "h": h},
                "spriteSourceSize": {"x": 0, "y": 0, "w": w, "h": h},
                "sourceSize": {"w": w, "h": h},
                "duration": duration,
                "rotated": False,
                "trimmed": False,
                "pose": index,
            }
        )
    atlas.save(folder / "s0.png", compress_level=3)
    write_json(
        folder / "s0.json",
        {
            "frames": records,
            "meta": {
                "image": "s0.png",
                "format": "RGBA8888",
                "size": {"w": atlas.width, "h": atlas.height},
                "scale": "1",
                "frameTags": tags,
                "anchor": [-left, -top],
                "source": archive,
            },
        },
    )
    return {
        "id": f"sprite:{bank}:s0",
        "source": archive,
        "category": "sprites",
        "kind": "sprite_sheet",
        "bank": bank,
        "section": 0,
        "frame_count": len(rows),
        "frames_dir": str(frames),
        "path": str(folder / "s0.png"),
        "json": str(folder / "s0.json"),
    }


def build(extracted, root):
    dimensions = sizes(extracted / "disc/SLUS_004.22")
    root = root.resolve()
    frames = root / "frames"
    frames.mkdir(parents=True)
    variants = defaultdict(dict)
    identities = {}
    prepared = []
    index = []
    pending = []
    known = defaultdict(list)
    report = {}
    stats = Counter()
    for source, files in sorted(assets(extracted / "catalog").items()):
        if "0x800e4000" not in files:
            continue
        slots = list(encounter_rows(source, files))
        stats["formations"] += len(
            {j for _, _, origin, _, _ in slots for j, _ in origin["slots"]}
        )
        if not slots:
            continue
        page = page_indices(files["0x0e001000"])
        palette = np.fromfile(files["0x80035800"], dtype="<u2")
        sections = json.loads(files["0x800d3800"].with_suffix(".json").read_text())[
            "sections"
        ]
        for enemy_id, name, origin, actor, record in slots:
            n = len(origin["slots"])
            stats["slots"] += n
            if actor is None:
                pending.append((dict(enemy_id=enemy_id, name=name, **origin), record))
                continue
            section = sections[actor["script_section"]]
            if source.endswith("/AREA198.EMI") and enemy_id == 181:
                actors = json.loads(
                    files["0x800e3800"].with_suffix(".json").read_text()
                )
                origin["layers"] = [a for a in actors if a["id"] in (780, 781, 792)]
                digest, rect, rows, tags, count = myria(
                    sections, actors, page, palette, dimensions
                )
            else:
                digest, rect, rows, tags, count = render(
                    section, lookup(page, palette, actor), dimensions
                )
            if origin["scene"] == 0xFFFF:
                stats["scriptedSlots"] += n
                stats["scriptedRecords"] += 1
            stats["resolvedSlots"] += n
            stats["firstStreamFrames"] += count * n
            stats["resolvedRecords"] += 1
            by_art = variants[enemy_id]
            if digest not in by_art:
                bank = f"enemy_{enemy_id:03}_{len(by_art):02}"
                by_art[digest] = bank
                src = export_sheet(root, bank, source, rect, rows, tags)
                prepared.append(src)
                frame_row = process_sheet(src, frames)
                index.append(frame_row)
                identities[frame_row["folder"]] = {
                    "group": "Enemies",
                    "character": f"{name} · #{enemy_id:03}",
                }
                report[bank] = {
                    "name": name,
                    "enemy_id": enemy_id,
                    "sha256": digest,
                    "origins": [],
                }
                stats["steps"] += len(rows)
                stats["uniqueFrames"] += frame_row["unique"]
                stats["animations"] += len(tags)
            sheet = by_art[digest]
            report[sheet]["origins"].append(dict(**origin, actor=actor))
            known[enemy_id, record].append(
                {"archive": source, "index": origin["index"], "sheet": sheet}
            )
    # Identical stats are a useful comparison, not evidence of a local spawn.
    unmatched = []
    for entry, record in pending:
        if matches := known.get((entry["enemy_id"], record)):
            entry["sameRecords"] = matches
        unmatched.append(entry)
    stats.update(
        {
            "distinctIds": len(variants),
            "sheets": len(index),
            "unmappedRecords": len(unmatched),
        }
    )
    write_json(root / "work/t2-prepared/prepared.json", {"sprites": prepared})
    write_json(frames / "index.json", index)
    write_json(root / "enemies.json", identities)
    write_json(
        root / "enemy-sources.json",
        {"stats": stats, "sheets": report, "unmapped": unmatched},
    )
    return stats


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "extracted", type=Path, help="Existing work/t1-extracted folder"
    )
    parser.add_argument("output", type=Path, help="A fresh standalone sprite project")
    args = parser.parse_args()
    print(json.dumps(build(args.extracted, args.output), indent=2))


if __name__ == "__main__":
    main()
