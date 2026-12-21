"""Build an optional sprite browser index from exported frames, without editing them."""

import argparse
import hashlib
import json
import re
from collections import defaultdict
from pathlib import Path

# PL and BPL archives store three party slots, in filename order.
PARTY = {
    "0": "Ryu (young)",
    "1": "Nina (young)",
    "2": "Garr",
    "3": "Teepo",
    "4": "Rei",
    "5": "Momo",
    "6": "Peco",
    "7": "Ryu (adult)",
    "8": "Nina (adult)",
    "9": "Ryu (pajamas)",
    "a": "Whelp",
}
SPECIAL = {
    "cryu": PARTY["0"],
    "rei": PARTY["4"],
    "ryu": PARTY["7"],
    "papy": PARTY["a"],
    "rt": "Rei (Weretiger)",
}


def identify(bank, section):
    party = re.fullmatch(r"(plchar_pl|bplchar_b(?:pl|rt)[du])([0-9a]{3})", bank)
    if party and section < 3:
        digit = party[2][section]
        if party[1].startswith("bplchar_brt") and digit == "4":
            return "Battle", SPECIAL["rt"]
        return ("Field" if bank.startswith("plchar") else "Battle"), PARTY[digit]
    if bank == "etc_start" and section < 3:
        return "Start", PARTY[str(section)]
    if section == 0:
        special = re.fullmatch(r"bplchar_(cryu|rei|ryu|papy|rt)[du]\d\d", bank)
        if special:
            return "Battle", SPECIAL[special[1]]
        dragon = re.fullmatch(r"bplchar_drg(\d\d)_\d\d", bank)
        if dragon:
            return "Dragon forms", f"Dragon {dragon[1]}"
    return "Other", f"{bank.upper()} · Section {section}"


# Directly reviewed cycles in the exported US field sheets. Facing is relative
# to the screen. Some characters use mirrored poses for the other side.
SIDES = ("Front", "Front diagonal", "Side", "Back diagonal", "Back")
WALKS = {
    "0": (
        8,
        (
            "Left",
            "Right",
            "Back",
            "Front",
            "Down left",
            "Down right",
            "Up left",
            "Up right",
        ),
    ),
    "1": (5, ("Up left", "Down right", "Left", "Front", "Back")),
    "2": (5, SIDES),
    "3": (5, ("Left", "Back", "Front", "Down left", "Up left")),
    "4": (15, ("Front", "Back", "Down left", "Up left", "Left")),
    "5": (25, SIDES),
    "6": (5, SIDES),
    "7": (29, ("Front", "Back", "Left", "Down left", "Up left")),
    "8": (25, ("Front", "Back", "Left", "Down left", "Up left")),
    "9": (6, ("Left", "Back", "Front", "Down left", "Up left")),
    "a": (5, SIDES),
}

# The two battle facings often have different tag numbers. These pairs
# identify the prone frames in BPLD and BPLU, respectively.
DOWNED = {
    "0": ((17, 18), (13, 14)),
    "1": ((10,), ()),
    "2": ((6,), (7,)),
    "3": ((11,), (11,)),
    "4": ((6,), (7,)),
    "5": ((7,), (7,)),
    "7": ((10,), (10,)),
    "8": ((11,), (6,)),
    "9": ((17, 18), (13, 14)),
    "a": ((3,), (4,)),
}


def motion(bank, section, number, length):
    if (bank.startswith("plchar_pl") or bank == "etc_start") and section < 3:
        digit = str(section) if bank == "etc_start" else bank[-3:][section]
        start, directions = WALKS[digit]
        step = number - start
        if digit == "4" and number < 5 and length == 12:
            return f"Idle · {number:02}"
        if 0 <= step < len(directions):
            if digit == "6" and length == 10:
                return f"Bounce · {directions[step]}"
            if length == 6:
                return f"Walk · {directions[step]}"
    if bank.startswith("bplchar_bpl") and section < 3:
        digit = bank[-3:][section]
        up = bank.startswith("bplchar_bplu")
        if number in DOWNED.get(digit, ((), ()))[up]:
            return f"Downed · {number:02}"
        if digit in ("0", "9") and number in (0, 1):
            return f"Idle · {number:02}"
        if digit in ("0", "9") and number == (10 if up else 6):
            return f"Surprised · {number:02}"
    return f"{'Pose' if length == 1 else 'Animation'} {number:02}"


def fingerprints(directory, frames):
    files = {}
    for frame in frames:
        filename = frame["file"]
        if not re.fullmatch(r"\d+\.png", filename):
            raise ValueError(f"Invalid frame name {filename}")
        if filename not in files:
            files[filename] = hashlib.sha256(
                (directory / filename).read_bytes()
            ).digest()
        yield (
            files[filename],
            tuple(frame["size"]),
            tuple(frame["offset"]),
            frame["duration"],
        )


def build(root):
    frames = root / "frames"
    sidecar = root / "enemies.json"
    enemies = json.loads(sidecar.read_text()) if sidecar.exists() else {}
    sheets = {}
    matches = defaultdict(list)
    for entry in sorted(
        json.loads((frames / "index.json").read_text()), key=lambda e: e["folder"]
    ):
        folder = entry["folder"]
        match = re.fullmatch(r"([a-zA-Z0-9_-]+)-s(\d+)", folder)
        if not match or folder in sheets:
            raise ValueError(f"Invalid or duplicate sprite folder {folder}")
        bank = match[1]
        section = int(match[2])
        if folder in enemies:
            group, character = enemies[folder]["group"], enemies[folder]["character"]
        else:
            group, character = identify(bank, section)
        data = json.loads((frames / folder / "frames.json").read_text())
        sequence = list(fingerprints(frames / folder, data["frames"]))
        animations = []
        sheets[folder] = {
            "character": character,
            "group": group,
            "bank": bank,
            "animations": animations,
        }
        for i, tag in enumerate(data["tags"]):
            start, end = tag["from"], tag["to"]
            loop = tag.get("loopFrom", start)
            if not 0 <= start <= loop <= end < len(sequence):
                raise ValueError(f"Invalid frame range for {folder}#{i}")
            signature = (
                data["scale"],
                tag["direction"],
                loop - start,
                tuple(sequence[start : end + 1]),
            )
            if folder in enemies or group == "Other":
                name = tag.get("name") or f"Animation {i:02}"
            else:
                name = motion(bank, section, i, end - start + 1)
            row = {
                "name": name,
                "from": start,
                "to": end,
            }
            if "loopFrom" in tag:
                row["loopFrom"] = loop
            animations.append(row)
            matches[signature].append((f"{folder}#{i}", row))
    for copies in matches.values():
        for _, row in copies:
            row.update(canonical=copies[0][0], aliases=len(copies))
    return {"version": 1, "sheets": sheets}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("project", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    index = build(args.project)
    args.output.parent.mkdir(exist_ok=True, parents=True)
    args.output.write_text(json.dumps(index, ensure_ascii=False, indent=2) + "\n")


if __name__ == "__main__":
    main()
