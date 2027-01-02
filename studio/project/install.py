"""Apply reviewed edits to a generated edition and rebuild its previews and index."""

import argparse
import json
import tempfile
from pathlib import Path
from zipfile import ZipFile

from PIL import Image

from faithful import catalog
from pack_writer import is_pack_file, iter_packs

from ..preview import preview_alpha
from ..styles import EDITIONS, edition_root
from ..textures import cook
from ..verify import verify_pack
from .regroup import publish


def stage_assets(root, target, row, edits):
    path = target / "packs" / row["file"]
    verify_pack(path, row)
    native = path.stem.replace(target.name + "-", "faithful-", 1)
    with ZipFile(path) as archive:
        for key in row["textures"]:
            file = f"{key}.png"
            if (edits / file).is_file() or (edits / "coverage" / file).is_file():
                dest = target / "upscaled" / path.stem / file
                dest.parent.mkdir(parents=True, exist_ok=True)
                with (
                    archive.open(f"media/render/{file}") as stream,
                    Image.open(stream) as rgb,
                ):
                    preview = rgb.convert("RGB")
                original = root / "originals" / native / file
                preview.putalpha(preview_alpha(archive, key, original, preview.size))
                preview.save(dest, compress_level=1)
                yield dest
            for layer in ("brightmaps", "coverage"):
                if (edits / layer / file).is_file():
                    dest = target / layer / file
                    dest.parent.mkdir(exist_ok=True)
                    dest.write_bytes(archive.read(f"media/{layer}/{file}"))
                    yield dest


def install(root, editions, edits):
    updates = []
    with tempfile.TemporaryDirectory(dir=root) as work:
        stage = Path(work)
        for edition in dict.fromkeys(editions):
            if edition not in EDITIONS:
                raise ValueError(f"Unknown edition {edition}")
            active = edition_root(root, edition)
            target = edition_root(stage, edition)
            packs = target / "packs"
            cook(active / "packs", edits, packs, optimize=True, changed_only=True)
            index = json.loads((packs / "catalog.json").read_text())
            for row in index["packs"]:
                updates.append(packs / row["file"])
                updates.extend(stage_assets(root, target, row, edits))
            for source in iter_packs(active / "packs"):
                if not (packs / source.name).exists():
                    (packs / source.name).hardlink_to(source)
            catalog(packs, edition)
            updates.extend([packs / "catalog.json", packs / "SHA256SUMS.txt"])
        outputs = [root / path.relative_to(stage) for path in updates]
        for output in outputs:
            if output.resolve() != output.absolute():
                raise ValueError(f"Refusing a linked destination {output}")
            output.parent.mkdir(exist_ok=True)
        publish(root, stage, outputs, [])
    return [p for p in outputs if is_pack_file(p)]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("edits", type=Path)
    parser.add_argument("edition", nargs="+", choices=EDITIONS)
    args = parser.parse_args()
    for path in install(args.root.resolve(), args.edition, args.edits):
        print(path.name)


if __name__ == "__main__":
    main()
