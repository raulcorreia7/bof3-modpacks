"""Cook a new 4× edition with the same render keys and pack boundaries as Faithful."""

import argparse
import tempfile
import zipfile
from concurrent.futures import ProcessPoolExecutor
from functools import partial
from io import BytesIO
from pathlib import Path

from PIL import Image

from faithful import catalog
from pack_writer import iter_packs, write_pack

from .processing.networks import DEFAULT_COMFY, DEFAULT_MODELS, MODELS
from .processing.treatment import Treatment
from .styles import EDITION_INFO, EDITIONS, edition_root


def load_originals(archive, folder):
    sources = {}
    for member in archive.namelist():
        if member.startswith("media/render/"):
            with Image.open(folder / Path(member).name) as original:
                sources[member] = original.convert("RGBA")
    return sources


def convert(path, edition, dest, treatment=None):
    """Reuse only key ownership, coverage and display policy across reconstructions."""
    name = path.stem.replace("faithful-", edition + "-", 1)
    group = name.split("-")[1]
    with zipfile.ZipFile(path) as archive:
        manifest = archive.read("mod.toml").replace(
            b"faithful-", (edition + "-").encode()
        )
        label = EDITION_INFO[edition]["label"]
        entries = {"mod.toml": manifest.replace(b"Faithful ", (label + " ").encode())}
        if "profile.toml" in archive.namelist():
            entries["profile.toml"] = archive.read("profile.toml").replace(
                b"[display.rendering]",
                b'[display.rendering]\nprecise_geometry = true\nmotion_interpolation = "standard"',
            )
        sources = load_originals(archive, path.parents[3] / "originals" / path.stem)
        for member in archive.namelist():
            if member.startswith("media/brightmaps/"):
                entries[member] = archive.read(member)
                mask = dest / "brightmaps" / Path(member).name
                mask.parent.mkdir(exist_ok=True)
                mask.write_bytes(entries[member])
        images = (
            (treatment or Treatment(edition)).render(sources, group) if sources else {}
        )
    if sources:
        folder = dest / "upscaled" / name
        folder.mkdir(parents=True)
        for member, source in sources.items():
            image = images[member]
            if image.mode != "RGB" or image.size != tuple(4 * n for n in source.size):
                raise ValueError(f"Incorrect output for {member}")
            buffer = BytesIO()
            image.save(buffer, format="PNG", compress_level=4)
            entries[member] = buffer.getvalue()
            image.putalpha(
                source.getchannel("A").resize(image.size, Image.Resampling.NEAREST)
            )
            image.save(folder / Path(member).name, compress_level=1)
    if sum(map(len, entries.values())) > 64 * 1024**2 or len(entries) > 1024:
        raise ValueError(f"{name} exceeds Enhanced limits")
    write_pack(dest / "packs" / f"{name}.zip", entries)


def build_edition(root, edition, comfy=DEFAULT_COMFY, models=DEFAULT_MODELS):
    source = edition_root(root, "faithful") / "packs"
    output = edition_root(root, edition)
    if output.exists():
        raise FileExistsError(f"Choose an unbuilt edition or a fresh project: {output}")
    paths = iter_packs(source, "faithful-")
    if not paths or edition not in EDITIONS[1:]:
        raise ValueError("Choose a derived edition in a project with Faithful packs")
    with tempfile.TemporaryDirectory(dir=output.parent) as temp:
        dest = Path(temp) / edition
        (dest / "packs").mkdir(parents=True)
        process = partial(convert, edition=edition, dest=dest)
        if edition in MODELS or edition in ("rework", "bicubic"):
            model = Treatment(edition, comfy, models)
            for i, path in enumerate(paths, 1):
                process(path, treatment=model)
                if i % 10 == 0:
                    print(f"{edition} {i}/{len(paths)}", flush=True)
        else:
            with ProcessPoolExecutor(6) as pool:
                list(pool.map(process, paths))
        catalog(dest / "packs", edition)
        dest.rename(output)
    print(f"{edition} built {len(paths)} archives in {output}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("edition", choices=EDITIONS[1:], nargs="+")
    parser.add_argument("--comfy", type=Path, default=DEFAULT_COMFY)
    parser.add_argument("--models", type=Path, default=DEFAULT_MODELS)
    args = parser.parse_args()
    for edition in dict.fromkeys(args.edition):
        build_edition(args.root, edition, args.comfy, args.models)


if __name__ == "__main__":
    main()
