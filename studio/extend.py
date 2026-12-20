"""Add previously unseen runtime captures to all editions as independent packs."""

import argparse
import json
import re
import shutil
import tempfile
from pathlib import Path

from PIL import Image

from faithful import catalog, collect, pack_group
from texture_pack import padded_rgb

from .preview import render
from .revamp import convert
from .styles import EDITIONS, edition_root
from .textures import extract, index_packs


def extend(root, folder, group):
    if not re.fullmatch("[a-z][a-z0-9]{0,20}", group):
        raise ValueError("Choose a simple lower-case group name")
    base = edition_root(root, "faithful") / "packs"
    existing = index_packs(base)
    new = {p.stem: p for p in folder.glob("*.bin") if p.stem not in existing}
    if not new:
        print("No unseen keys")
        return
    if list(base.glob(f"faithful-{group}-*.pk4")):
        raise ValueError("Choose an unused group name")
    with tempfile.TemporaryDirectory(dir=root) as work:
        stage = Path(work)
        captures = stage / "captures"
        captures.mkdir()
        sources = {}
        for key, path in new.items():
            for file in (path, path.with_suffix(".json")):
                shutil.copyfile(file, captures / file.name)
            sources[key] = str(path.resolve())
        collect([(group, captures)])
        images = []
        for key, path in new.items():
            w, h, rgb = padded_rgb(path)
            output = stage / f"{key}.png"
            Image.frombytes("RGB", (w, h), rgb).resize(
                (4 * w, 4 * h), Image.Resampling.BICUBIC
            ).save(output)
            images.append(output)
        packs = edition_root(stage, "faithful") / "packs"
        packs.mkdir(parents=True)
        pack_group(packs, group, images)
        extract(packs, sources, stage / "originals")
        render(stage)
        for edition in EDITIONS[1:]:
            (edition_root(stage, edition) / "packs").mkdir(parents=True)
            for path in packs.glob("*.pk4"):
                convert(path, edition)
        for path in (stage / "originals").glob("faithful-*"):
            path.rename(root / "originals" / path.name)
        for edition in EDITIONS:
            target = edition_root(root, edition)
            for kind in ("packs", "upscaled"):
                for path in (edition_root(stage, edition) / kind).iterdir():
                    path.rename(target / kind / path.name)
            catalog(target / "packs", edition)
        original = root / "originals/textures.json"
        records = json.loads(original.read_text()) + json.loads(
            (stage / "originals/textures.json").read_text()
        )
        original.write_text(json.dumps(records, indent=1))
        manifest = root / "sources.json"
        manifest.write_text(json.dumps(json.loads(manifest.read_text()) | sources))
        print(len(new), "new keys,", len(records), "total")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("root", "captures"):
        parser.add_argument(name, type=Path)
    parser.add_argument("group")
    args = parser.parse_args()
    extend(args.root, args.captures, args.group)


if __name__ == "__main__":
    main()
