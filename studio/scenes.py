"""Pair shots only when both replays loaded the same sequence of game images."""

import argparse
import json
import re
import shutil
import tempfile
from pathlib import Path

from PIL import Image

from .rendering.frames import compare, stage_group
from .rendering.routes import checked_report
from .styles import EDITIONS

__all__ = ("compare", "details", "main", "publish", "screenshots", "shots")


def shots(root, label, left, right, folder, *, ticks=None, native=False):
    images = checked_report(left)["images"]
    if images != checked_report(right)["images"]:
        raise ValueError(f"Replay diverged in {right}")
    dest = root / "scenes" / folder
    dest.mkdir(parents=True, exist_ok=True)
    for path in sorted(right.glob("shot-*.png"), key=lambda p: int(p.stem[5:])):
        tick = int(path.stem[5:])
        if ticks is not None and tick not in ticks:
            continue
        active = [r["image"] for r in images if r["vblank"] <= tick]
        area = next(
            (
                match[0]
                for name in reversed(active)
                if name not in ("emi/world00/area030/04", "emi/world00/area030/05")
                and (match := re.search(r"area\d{3}", name))
            ),
            "",
        )
        before, after = f"a-{tick}", f"b-{tick}"
        sources = {before: left / path.name, after: path}
        metrics = stage_group(dest, tick, sources, before, {before} if native else ())
        urls = [(dest / f"{name}.png").relative_to(root).as_posix() for name in sources]
        yield [label, area, tick, active[-1], *metrics[after], *urls]


def details(root, wiring):
    story = wiring / "story-matrix"
    light = wiring / "authored-lights"
    pairs = [
        ("icons", story / "original", story / "revamp", {56100, 61000, 61320}),
        ("items", story / "original", story / "faithful-items", {58700, 61320, 61530}),
        (
            "lamps",
            light / "fixed-balanced-base",
            light / "fixed-balanced-curated",
            {2500},
        ),
        ("brightmap", wiring / "camp-unkeyed", wiring / "camp-balanced", None),
    ]
    for name, left, right, ticks in pairs:
        if (left / "report.json").is_file() and (right / "report.json").is_file():
            yield from shots(
                root,
                name,
                left,
                right,
                name,
                ticks=ticks,
                native=name in {"icons", "items"},
            )


def screenshots(root, folder):
    from .desktop import TABS

    destination = root / "scenes/studio"
    images = [folder / f"{tab}.png" for tab in TABS]
    for path in images:
        with Image.open(path, formats=("PNG",)) as image:
            if min(image.size) < 640 or not image.convert("RGB").getbbox():
                raise ValueError(f"Unusable Studio screenshot {path}")
    destination.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=destination) as tmp:
        for path in images:
            staged = Path(tmp) / path.name
            shutil.copyfile(path, staged)
            staged.replace(destination / path.name)


def publish(root, wiring):
    from .rendering.widescreen import rows as wide_rows

    records = list(details(root, wiring))
    story = wiring / "story-matrix"
    if (story / "index.json").is_file() or (story / "selection.json").is_file():
        from .rendering.story import story_rows

        records.extend(
            story_rows(root, wiring, selection=not (story / "index.json").is_file())
        )
    else:
        for mode in ("sharp", "balanced", "radiant", *EDITIONS[1:]):
            if (wiring / mode / "report.json").is_file():
                records.extend(shots(root, mode, wiring / "plain", wiring / mode, mode))
    if (wiring / "widescreen/index.json").is_file():
        records.extend(wide_rows(root, wiring))
    elif (wiring / "uw-final/report.json").is_file():
        records.extend(
            shots(root, "ultrawide", wiring / "uw", wiring / "uw-final", "ultrawide")
        )
    fields = wiring / "field-matrix"
    if any(
        index.is_file()
        for index in (
            fields / "index.json",
            fields / "selection.json",
            wiring / "field4x/index.json",
        )
    ):
        from .rendering.fields import field_rows

        selection = (
            not (fields / "index.json").is_file()
            and (fields / "selection.json").is_file()
        )
        records.extend(field_rows(root, wiring, selection=selection))
    from .rendering.fields import ROUTES

    for route in json.loads(ROUTES.read_text()):
        if not (wiring / "fields" / route / "log/report.json").is_file():
            continue
        records.extend(
            shots(
                root,
                "field",
                wiring / "controls" / route,
                wiring / "fields" / route / "log",
                route,
            )
        )
    return catalog(root, records)


def catalog(root, records=None, *, extra=None):
    """Retain project-local field checks when refreshing the stock gallery."""
    index = root / "scenes/index.json"
    if index.is_symlink() or index.parent.is_symlink():
        raise ValueError(f"Expected a local gallery at {index.parent}")
    original = index.read_bytes() if index.exists() else None
    existing = [] if original is None else json.loads(original)
    if not isinstance(existing, list) or not all(
        isinstance(row, list) and len(row) == 9 for row in existing
    ):
        raise ValueError(f"Unexpected scene index at {index}")
    if records is None:
        records = existing
    else:
        records.extend(row for row in existing if row[0] == "patch")
    if extra and not any(row[0] == "patch" and row[7:] == extra[7:] for row in records):
        records.append(extra)
    if not records:
        raise ValueError(f"No matched scene captures for {root}")
    payload = json.dumps(records, separators=(",", ":")).encode()
    if payload == original:
        return records
    with tempfile.TemporaryDirectory(dir=index.parent) as tmp:
        output = Path(tmp) / index.name
        output.write_bytes(payload)
        if (index.read_bytes() if index.exists() else None) != original:
            raise ValueError(
                "Another process changed the scene index. Run the check again."
            )
        output.replace(index)
    return records


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("build", type=Path, nargs="?", default=Path("build"))
    parser.add_argument("--screenshots", type=Path, help="Include one Rune PNG per tab")
    args = parser.parse_args()
    root = args.root.resolve()
    records = publish(root, args.build / "validation")
    if args.screenshots:
        screenshots(root, args.screenshots)
    for label in sorted({r[0] for r in records}):
        rows = [r for r in records if r[0] == label]
        print(
            label,
            len(rows),
            len({r[1] for r in rows if r[1]}),
            sum(r[5] > 0 for r in rows),
            sum(r[6] for r in rows),
        )


if __name__ == "__main__":
    main()
