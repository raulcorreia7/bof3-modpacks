"""List optional guided-tour assets from the same manifest embedded by Rune."""

import json
import re
from collections.abc import Iterator
from pathlib import Path

_MANIFEST = Path(__file__).with_suffix(".json")
_ASSET = re.compile(
    r"(?:scenes|originals|editions|items|workflows|casts/clips|audio/music|"
    r"sprite-editions|work/t2-prepared/(?:sprites|meshes|audio))"
    r"(?:/[a-zA-Z0-9_][a-zA-Z0-9_.-]*)+\.(?:png|webm|wav|glb)"
)


def resources(root: Path) -> Iterator[str]:
    """Only bundled, project-relative paths. Never follow project symlinks."""
    spec = json.loads(_MANIFEST.read_bytes())
    if spec["version"] != 1:
        raise ValueError("Unsupported Showcase manifest")
    paths = {*spec["sound"], *spec["cast"], spec["recording"]}
    for chapter in spec["chapters"].values():
        paths.update(chapter["images"])
        if "model" in chapter:
            paths.add(chapter["model"])
    for name in sorted(paths):
        if not _ASSET.fullmatch(name):
            raise ValueError(f"Invalid Showcase path {name}")
        path = root
        for part in name.split("/"):
            path /= part
            if path.is_symlink():
                break
        else:
            if path.is_file():
                yield name
