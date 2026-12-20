"""Pair shots only when both replays loaded the same sequence of game images."""

import json
import re
import shutil
import sys
from pathlib import Path

from PIL import Image, ImageChops


def compare(first, second):
    with Image.open(first) as a, Image.open(second) as b:
        if a.size != b.size:
            raise ValueError(f"Different sizes for {first} and {second}")
        diff = ImageChops.difference(a.convert("RGB"), b.convert("RGB"))
        r, g, blue = diff.split()
        hist = ImageChops.lighter(ImageChops.lighter(r, g), blue).histogram()
        pixels = sum(hist)
        return (
            round(100 * (pixels - hist[0]) / pixels, 4),
            max(i for i, v in enumerate(hist) if v),
            not b.convert("RGB").getbbox(),
        )


def shots(root, label, left, right, folder):
    images = json.loads((left / "report.json").read_text())["images"]
    if images != json.loads((right / "report.json").read_text())["images"]:
        raise ValueError(f"Replay diverged in {right}")
    dest = root / "scenes" / folder
    dest.mkdir(parents=True, exist_ok=True)
    for path in sorted(right.glob("shot-*.png"), key=lambda p: int(p.stem[5:])):
        tick = int(path.stem[5:])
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
        percent, peak, blank = compare(left / path.name, path)
        urls = []
        for side, source in (("a", left / path.name), ("b", path)):
            output = dest / f"{side}-{tick}.png"
            shutil.copyfile(source, output)
            urls.append(output.relative_to(root).as_posix())
        yield [label, area, tick, active[-1], percent, peak, blank, *urls]


def main():
    root = Path(sys.argv[1])
    build = Path(sys.argv[2])
    wiring = build / "validation"
    records = []
    for mode in ("sharp", "balanced", "radiant", "revamp", "amber", "jade", "dusk"):
        records.extend(shots(root, mode, wiring / "plain", wiring / mode, mode))
    records.extend(
        shots(
            root,
            "brightmap",
            wiring / "camp-unkeyed",
            wiring / "camp-balanced",
            "brightmap",
        )
    )
    records.extend(
        shots(root, "ultrawide", wiring / "uw", wiring / "uw-final", "ultrawide")
    )
    for route in json.loads(Path("field_routes.json").read_text()):
        records.extend(
            shots(
                root,
                "field",
                wiring / "controls" / route,
                wiring / "fields" / route / "log",
                route,
            )
        )
    (root / "scenes/index.json").write_text(json.dumps(records))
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
