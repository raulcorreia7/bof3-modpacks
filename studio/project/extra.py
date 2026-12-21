r"""Build the optional USA field draws in a fresh, standalone Studio project.

Use the capture folder from supplement --extra-directory. Keep Python and
zlib versions fixed for byte-identical archive checksums.

Open the default project in the editor with
  python -m studio desktop --root OUT --tab textures

Mount a matching add-on alongside a separate Studio project with
  python -m studio launch --root BASE --edition revamp -- \
    --pack OUT/editions/revamp/packs/revamp-fieldextras-01.pk4
"""

import argparse
import shutil
import tempfile
from pathlib import Path

from .. import revamp, verify
from ..processing.networks import DEFAULT_COMFY, DEFAULT_MODELS
from ..rendering import landmarks
from ..styles import EDITIONS, edition_root
from . import base, seed

GROUP = "fieldextras"
DEFAULT_EDITIONS = ("faithful", "revamp")
EXTRA_DIGEST = "f9637882ca5c59888968a16cd2a3b9434a195da26eded5deb67c0356ed944f29"


def capture_keys(folder: Path) -> list[str]:
    if not folder.is_dir():
        raise NotADirectoryError(folder)
    keys = sorted(path.stem for path in folder.glob("*.bin"))
    landmarks.check_keys(keys, EXTRA_DIGEST, "extra field captures")
    expected = {key + ext for key in keys for ext in (".bin", ".json")}
    for path in folder.iterdir():
        if path.is_symlink() or not path.is_file() or path.name not in expected:
            raise ValueError(f"Unexpected capture entry {path}")
        expected.remove(path.name)
    if expected:
        raise ValueError(f"Missing capture {min(expected)}")
    return keys


def build(
    captures: Path,
    output: Path,
    editions=DEFAULT_EDITIONS,
    *,
    comfy=DEFAULT_COMFY,
    models=DEFAULT_MODELS,
) -> list[Path]:
    if output.exists() or output.is_symlink():
        raise FileExistsError(output)
    if output.resolve().is_relative_to(captures.resolve()):
        raise ValueError("Use separate capture and output directories")
    selected = tuple(dict.fromkeys(editions))
    if not selected or set(selected) - set(EDITIONS):
        raise ValueError("Choose at least one known edition")
    keys = capture_keys(captures)
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as temp:
        release = Path(temp) / "release"
        project = Path(temp) / "project"
        source = release / "captures"
        shutil.copytree(captures, source / GROUP)
        base.make_packs(release, source, [])
        seed.seed(release, project)
        originals = verify.verify_originals(project, complete=True)
        if sorted(originals) != keys or any(
            row["pack"] != f"faithful-{GROUP}-01" for row in originals.values()
        ):
            raise ValueError("Unexpected field add-on membership")

        for edition in selected:
            if edition != "faithful":
                revamp.build_edition(project, edition, comfy, models)
            verify.verify_textures(
                project, edition, originals=originals, complete=True, pixels=True
            )
        # Derived editions need Faithful's pack boundaries only during cooking.
        if "faithful" not in selected:
            edition_root(project, "faithful").rename(Path(temp) / "faithful")
        project.rename(output)
    return [
        edition_root(output, edition) / "packs" / f"{edition}-{GROUP}-01.pk4"
        for edition in selected
    ]


def main():
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("captures", type=Path)
    parser.add_argument("output", type=Path)
    choice = parser.add_mutually_exclusive_group()
    choice.add_argument(
        "--edition",
        choices=EDITIONS,
        action="append",
        help="Repeat to select editions. Defaults to Faithful and Revamp.",
    )
    choice.add_argument("--all", action="store_true", help="Build all 20 editions")
    parser.add_argument("--comfy", type=Path, default=DEFAULT_COMFY)
    parser.add_argument("--models", type=Path, default=DEFAULT_MODELS)
    args = parser.parse_args()
    editions = EDITIONS if args.all else args.edition or DEFAULT_EDITIONS
    for pack in build(
        args.captures, args.output, editions, comfy=args.comfy, models=args.models
    ):
        print(pack)


if __name__ == "__main__":
    main()
