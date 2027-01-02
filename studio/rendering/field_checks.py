"""Replay a private field patch and its untouched 1× control at the same tick."""

import hashlib
import json
import re
import tempfile
from pathlib import Path

from .. import paths, scenes
from ..project.config import load
from . import fields
from .frames import digest


def options(parser):
    group = parser.add_argument_group("Check a field edit against the disc at 1×")
    group.add_argument(
        "--test-pack",
        type=Path,
        help="Local asset ZIP (or legacy PK4) to mount on the second run",
    )
    group.add_argument(
        "--json", action="store_true", help="Print the published scene row as JSON"
    )
    group.add_argument("--area", type=int, help="One area number from 0 to 199")
    group.add_argument(
        "--camera",
        type=int,
        nargs=3,
        metavar=("X", "Y", "TICK"),
        help="Warp directly to this map cell and capture at this VBlank",
    )


def validate_options(parser, args):
    if args.test_pack is None:
        if args.area is not None or args.camera or args.json:
            parser.error("--area, --camera and --json require --test-pack")
        return
    if args.only or args.discover or args.modes:
        parser.error("Use --area and optionally --camera for a pack check")
    if args.area is None or not 0 <= args.area < 200:
        parser.error("--test-pack needs --area 0–199")
    if args.camera:
        x, y, tick = args.camera
        if not (0 <= x < 256 and 0 <= y < 256 and 2200 < tick <= 36000):
            parser.error(
                "Use cell coordinates 0–255 and a capture tick from 2201 to 36000"
            )
    if not args.test_pack.is_file() or args.test_pack.suffix.lower() not in (
        ".zip",
        ".pk4",
    ):
        parser.error("Choose an existing Enhanced asset ZIP or PK4")


def configure(args):
    """Match the editor's open disc and keep managed builds in their own project."""
    root = args.root = args.root.expanduser().resolve()
    if load(root) is not None:
        if not args.validation:
            args.validation = paths.build_root(root) / "validation"
    elif args.disc is None and (root / "disc/SLUS_004.22").is_file():
        args.disc = root / "disc"
    args.disc = paths.disc_for(root, args.disc)


def camera(args, work, area):
    if args.camera:
        x, y, tick = args.camera
        return [[args.area, x, y]], tick
    for _, steps, areas in fields.route_jobs(args, work):
        if area in areas:
            return steps, areas[area]
    raise ValueError(f"No recorded route for {area}")


def check(args):
    asset = args.test_pack.resolve()
    area = f"area{args.area:03}"
    source = digest(asset)
    with tempfile.TemporaryDirectory() as temp:
        work = Path(temp)
        steps, tick = camera(args, work, area)
        original, edited = work / "original", work / "edited"
        reference = None
        for output, patch in ((original, None), (edited, asset)):
            fields.capture(
                args.binary,
                args.disc,
                args.input,
                args.seed,
                output,
                steps,
                [tick],
                [],
                "original",
                asset_pack=patch,
            )
            reference = fields.validate(output, {area: tick}, reference, "original")
            mounted = re.search(
                r"\bmounted [1-9]\d* assets \([a-f0-9]{64}\)",
                (output / "log.txt").read_text(),
            )
            if bool(mounted) != bool(patch):
                raise ValueError("Unexpected asset mount state during the field check")
        if digest(asset) != source:
            raise ValueError("The pack changed during capture. Run the check again.")

        # A long hold can produce identical images on different ticks or
        # cameras. A shared link needs the exact route as well as both images.
        image = f"shot-{tick}.png"
        identity = [
            source,
            steps,
            tick,
            digest(original / image),
            digest(edited / image),
        ]
        key = hashlib.sha256(
            json.dumps(identity, separators=(",", ":")).encode()
        ).hexdigest()[:16]
        folder = f"check-{area}-{key}"
        label = " ".join(asset.stem.split())[:48]
        root = args.root.resolve()
        (row,) = scenes.shots(root, "patch", original, edited, folder, ticks={tick})
        row[1] = area
        view = (
            f"Cell {args.camera[0]}, {args.camera[1]}"
            if args.camera
            else "Recorded route"
        )
        title = [f"Area {args.area:03}", view]
        if label and label.casefold() != area:
            title.append(label)
        row[3] = " · ".join([*title, source[:12]])
        records = scenes.catalog(root, extra=row)
        if args.json:
            saved = next(r for r in records if r[0] == "patch" and r[7:] == row[7:])
            print(json.dumps(saved))
            return
        print(
            f"{row[3]} · tick {tick} · {row[4]:.4f}% pixels changed · peak {row[5]}/255"
        )
        print(f"Scenes → Field edits · /app/#scenes?scene={folder}")
