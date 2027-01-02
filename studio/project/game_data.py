"""Publish prepared USA game tables and cook validated Enhanced data mods."""

import argparse
import json
import re
from io import BytesIO
from pathlib import Path

from pack_writer import write_pack

from .indexes import publish_catalog

CATEGORIES = ("items", "weapons", "armor", "accessories", "vital_items")
COUNTS = dict(
    zip(CATEGORIES, (92, 83, 68, 52, 16), strict=True), spells=228, shops=40, growth=693
)
CHARACTERS = ("Ryu", "Nina", "Garr", "Teepo", "Rei", "Momo", "Peco")
GLOBAL = {
    "items": ("Items", "price flags"),
    "weapons": ("Weapons", "price weight power element equipability"),
    "armor": ("Armor", "price weight power equipability"),
    "accessories": ("Accessories", "price weight equipability"),
    "spells": ("Spells", "cost power element targeting flags"),
    "shops": (
        "Shops",
        "count " + " ".join(f"category{i} item{i}" for i in range(1, 12)),
    ),
    "growth": (
        "Level growth",
        "exp hp ap power defense agility intelligence ability extra_ability",
    ),
}
LOCAL = {
    "enemies": (
        "Enemy templates",
        "hp ap power defense agility intelligence exp zenny level",
    ),
    "formations": ("Encounter formations", "weight"),
}
LABELS = {
    "exp": "EXP",
    "hp": "HP",
    "ap": "AP",
    "cost": "AP cost",
    "equipability": "Equip mask",
}
HELP = {
    "price": "Shop price in zenny.",
    "equipability": "Character equipability bitmask.",
    "flags": "Packed flags. Preserve unrelated bits.",
    "element": "Element bitmask.",
    "targeting": "Targeting flags. This is separate from ability flags.",
    "count": "Number of active slots, starting at slot 1.",
    "ability": "Spell ID learned at this level. Zero means none.",
    "extra_ability": "Second learned spell ID. Zero means none.",
}


def field(table, key):
    label = LABELS.get(key, key.replace("_", " ").capitalize())
    high = 65535 if table == "enemies" or key in ("price", "exp") else 255
    description = HELP.get(key)
    if table == "growth" and key in ("power", "defense", "agility", "intelligence"):
        high = 15
    elif key in ("ability", "extra_ability"):
        high = COUNTS["spells"] - 1
    elif table == "shops" and key == "count":
        high = 11
    elif table == "shops":
        category = key.startswith("category")
        high = 4 if category else 255
        label = f"Slot {re.search(r'[0-9]+', key)[0]} " + (
            "category" if category else "item ID"
        )
        description = (
            "0 items, 1 weapons, 2 armor, 3 accessories, 4 vital items."
            if category
            else "Maximum ID by category is 91, 82, 67, 51 or 15, respectively."
        )
    elif table == "formations":
        description = "Cumulative draw from 1 to 16 in slot order. Excess weight can hide later rows."
    result = {"id": key, "label": label, "min": 0, "max": high}
    if description:
        result["description"] = description
    return result


def checked(value, low, high, label):
    if type(value) is not int or not low <= value <= high:
        raise ValueError(f"{label} must be an integer from {low} to {high}")
    return value


def record(index, name, fields, source, area=None):
    values = {
        f["id"]: checked(source[f["id"]], f["min"], f["max"], f["id"]) for f in fields
    }
    row = {"id": index, "name": name, "values": values}
    if area is not None:
        row["area"] = area
    return row


def global_rows(tables, table, fields):
    source = {"spells": "abilities", "growth": "level-growth"}.get(table, table)
    rows = json.loads((tables / f"{source}.json").read_bytes())
    if len(rows) != COUNTS[table]:
        raise ValueError(f"Expected {COUNTS[table]} {table} records")
    for i, row in enumerate(rows):
        if table == "shops":
            name = f"Shop {i}"
            if len(row["slots"]) != 11:
                raise ValueError(f"Expected 11 stock slots in {name}")
            for j, slot in enumerate(row["slots"], 1):
                row[f"category{j}"] = slot["item_type"]
                row[f"item{j}"] = slot["item_index"]
        elif table == "growth":
            name = f"{CHARACTERS[i // 99]} · Level {i % 99 + 1}"
            row.update(
                intelligence=row["intellect"], extra_ability=row["ability_candidate"]
            )
        else:
            name = row["name"] or f"Unnamed {table} row {i}"
            if table == "spells":
                row.update(targeting=row["flags"], flags=row["ability_flags"])
        yield record(i, name, fields, row)


def local_rows(folder, tables):
    seen = set()
    for path in sorted(folder.glob("*.json")):
        match = re.fullmatch(r"world[0-9]{2}_area([0-9]{3})", path.stem)
        if not match:
            continue
        area = checked(int(match[1]), 0, 199, "Area")
        if area in seen:
            raise ValueError(f"Duplicate area {area}")
        seen.add(area)
        data = json.loads(path.read_bytes())
        if len(data["enemies"]) != 8 or len(data["encounters"]) != 8:
            raise ValueError(f"Unexpected encounter layout in {path}")
        names = {}
        enemies = tables["enemies"]
        formations = tables["formations"]
        for i, row in enumerate(data["enemies"]):
            if not row["name"]:
                continue
            names[i] = row["name"]
            row["intelligence"] = row["intellect"]
            name = f"{row['name']} · Enemy {row['enemy_id']}"
            enemies["rows"].append(record(i, name, enemies["fields"], row, area))
        for i, row in enumerate(data["encounters"]):
            slots = [s for s in row["enemies"] if s != 255]
            if not slots or not all(s in names for s in slots):
                continue
            name = " + ".join(names[s] for s in slots)
            values = {"weight": row["appearance_rate"]}
            formations["rows"].append(
                record(i, name, formations["fields"], values, area)
            )


def catalog(root: Path) -> dict:
    data = root / "work/t2-prepared/data"
    tables = {}
    for key, (title, names) in (GLOBAL | LOCAL).items():
        fields = [field(key, k) for k in names.split()]
        rows = list(global_rows(data / "tables", key, fields)) if key in GLOBAL else []
        tables[key] = {"id": key, "label": title, "fields": fields, "rows": rows}
    local_rows(data / "encounters", tables)
    return {"version": 1, "tables": list(tables.values())}


def index(root, output):
    publish_catalog(output, catalog(root))


def require_keys(obj, keys, label):
    if not isinstance(obj, dict) or set(obj) != set(keys):
        raise ValueError(f"{label} requires exactly {', '.join(keys)}")


def metadata(edits):
    require_keys(edits, ("version", "id", "name", "changes"), "Edit document")
    checked(edits["version"], 1, 1, "Edit version")
    slug = edits["id"]
    name = edits["name"]
    if (
        not isinstance(slug, str)
        or len(slug) > 128
        or not re.fullmatch(r"[a-z0-9]+(?:-[a-z0-9]+)*", slug)
    ):
        raise ValueError(
            "Use lowercase letters, digits and single internal hyphens for the pack ID (1–128 bytes)"
        )
    if (
        not isinstance(name, str)
        or not name
        or not name.isprintable()
        or name != name.strip()
        or len(name.encode()) > 128
    ):
        raise ValueError("Use a trimmed printable pack name of 1–128 UTF-8 bytes")
    if not isinstance(edits["changes"], list) or not edits["changes"]:
        raise ValueError("Provide at least one changed row")


def check_stock(values):
    for i in range(1, values["count"] + 1):
        category = CATEGORIES[values[f"category{i}"]]
        checked(
            values[f"item{i}"], 0, COUNTS[category] - 1, f"Shop slot {i} {category} ID"
        )


def patch_values(fields, values, ranges):
    if not isinstance(fields, dict) or not fields:
        raise ValueError("Provide at least one changed field")
    for key, value in fields.items():
        if key not in ranges:
            raise ValueError(f"Unknown or read-only field {key}")
        checked(value, *ranges[key], key)
        if value == values[key]:
            raise ValueError(f"Unchanged value for {key}")
    return fields.copy()


def growth_fields(fields):
    # The upper and lower nibbles share a byte. Preserve another mod's
    # adjustment to the untouched half by reading the current named field.
    for high, low in (("power", "defense"), ("agility", "intelligence")):
        packed = f"{high}_{low}"
        if high in fields and low in fields:
            fields[packed] = 16 * fields.pop(high) + fields.pop(low)
        elif high in fields:
            fields[packed] = f"{16 * fields.pop(high)}+row.{packed}%16"
        elif low in fields:
            fields[packed] = f"math.floor(row.{packed}/16)*16+{fields.pop(low)}"


def patches(tables, changes):
    lookup = {
        (t["id"], r.get("area"), r["id"]): r["values"]
        for t in tables
        for r in t["rows"]
    }
    limits = {
        t["id"]: {f["id"]: (f["min"], f["max"]) for f in t["fields"]} for t in tables
    }
    result = {}
    budget = 0
    for change in changes:
        table = change.get("table") if isinstance(change, dict) else None
        if not isinstance(table, str) or table not in limits:
            raise ValueError("Unknown game data table")
        local = table in LOCAL
        keys = ["table", "id", "fields"]
        if local:
            keys.append("area")
        require_keys(change, keys, table)
        area = checked(change["area"], 0, 199, "Area") if local else None
        index = checked(change["id"], 0, 7 if local else COUNTS[table] - 1, table)
        key = (table, area, index)
        if key not in lookup or key in result:
            raise ValueError(f"Missing or duplicate {table} row {index} in area {area}")
        original = lookup[key]
        fields = patch_values(change["fields"], original, limits[table])
        if table == "shops":
            check_stock(original | fields)
        if table == "growth":
            growth_fields(fields)
        if not local:
            budget += len(fields)
            if budget > 1024:
                raise ValueError("Enhanced allows 1024 global writes per pack")
        result[key] = fields
    return result


def script_line(table, index, fields):
    prefix = f'"{table}",{index}'
    values = ",".join(f"{key}={value}" for key, value in sorted(fields.items()))
    patch = f"data.patch({prefix},{{{values}}})"
    if any(isinstance(v, str) for v in fields.values()):
        return f"do local row=data.get({prefix}) {patch} end"
    return patch


def cook(root: Path, edits: dict) -> bytes:
    metadata(edits)
    rows = patches(catalog(root)["tables"], edits["changes"])
    startup = []
    areas = {}
    for (table, area, i), fields in sorted(rows.items()):
        script = startup if area is None else areas.setdefault(area, [])
        script.append(script_line(table, i, fields))
    manifest = [
        "api_version = 1",
        "api = 1",
        f'id = "{edits["id"]}"',
        f"name = {json.dumps(edits['name'], ensure_ascii=False)}",
    ]
    entries = {}
    if startup:
        entries["scripts/data.luau"] = ("\n".join(startup) + "\n").encode()
    if areas:
        manifest.append('capabilities = ["data.write"]')
        control = ['mod.on("area.enter",function(area)']
        for area, lines in sorted(areas.items()):
            control.extend([f"if area=={area} then", *lines, "end"])
        control.append("end)")
        entries["scripts/control.luau"] = ("\n".join(control) + "\n").encode()
    entries["mod.toml"] = ("\n".join(manifest) + "\n").encode()
    output = BytesIO()
    write_pack(output, entries)
    return output.getvalue()


def unique(pairs):
    row = dict(pairs)
    if len(row) != len(pairs):
        raise ValueError("Duplicate JSON field")
    return row


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    export = commands.add_parser(
        "index", help="Export a private editor index from T2 tables"
    )
    export.add_argument("root", type=Path)
    export.add_argument("output", type=Path)
    build = commands.add_parser(
        "build", help="Validate a JSON recipe and create a new ZIP pack"
    )
    build.add_argument("root", type=Path)
    build.add_argument("edits", type=Path)
    build.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        if args.command == "index":
            index(args.root, args.output)
        else:
            if args.output.suffix.lower() not in (".zip", ".pk4"):
                parser.error("Choose a new .zip (or legacy .pk4) file")
            edits = json.loads(args.edits.read_bytes(), object_pairs_hook=unique)
            packed = cook(args.root, edits)
            args.output.parent.mkdir(exist_ok=True, parents=True)
            with args.output.open("xb") as file:
                file.write(packed)
    except (ValueError, OSError) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    main()
