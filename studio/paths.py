"""Resolve Studio and Enhanced paths at invocation time, including in child processes."""

import os
import shutil
from pathlib import Path

STUDIO_DIR = Path(__file__).resolve().parent
MODS_DIR = STUDIO_DIR.parent


def _configured(name):
    value = os.getenv(name)
    return Path(value).expanduser().resolve() if value else None


def studio_root():
    return _configured("BOF3_MODPACKS_ROOT") or Path.home() / "bof3-tools"


def enhanced_root():
    return _configured("BOF3_ENHANCED_ROOT") or MODS_DIR.parent / "enhanced"


def binary():
    return (
        _configured("BOF3_BINARY")
        or enhanced_root() / "build/linux-x64/bin/bof3-enhanced"
    )


def bof3_tool(path=None):
    """Resolve the same message and VAB codec for cataloguing and editing."""
    bundled = MODS_DIR / "build/tools/bof3"
    return shutil.which(
        path or os.getenv("BOF3_TOOL") or (bundled if bundled.is_file() else "bof3")
    )


def tree():
    return _configured("BOF3_TREE")


def decomp_root():
    """Explicit Enhanced checkouts carry their own matching overlay definitions."""
    local = MODS_DIR.parent / "decomp"
    bundled = enhanced_root() / "third_party/bof3-decomp"
    if bundled.is_dir() and (os.getenv("BOF3_ENHANCED_ROOT") or not local.is_dir()):
        return bundled
    return local


def disc(path=None, *, allow_tree=True):
    """Choose one input. An explicitly configured image always outranks a disc tree."""
    if path:
        return path
    if image := _configured("BOF3_DISC"):
        return image
    if allow_tree and (folder := tree()):
        return folder
    for folder in dict.fromkeys((MODS_DIR.parent / "decomp", decomp_root())):
        images = list((folder / "inputs/external").glob("*USA*.cue"))
        if len(images) == 1:
            return images[0]
        if images:
            break
    raise ValueError("Choose one USA disc with --disc or BOF3_DISC")


def require_disc(parser, path, *, allow_tree=True):
    try:
        return disc(path, allow_tree=allow_tree)
    except ValueError as error:
        parser.error(str(error))


def build_root(root):
    """Managed projects carry their own private build state wherever they move."""
    from .project.config import load

    root = Path(root).expanduser().resolve()
    if load(root) is None:
        return root.with_name(root.name + "-build")
    state = root / ".studio"
    if state.is_symlink() or (state / "build").is_symlink():
        raise ValueError("Use a local project build directory")
    return state / "build"


def disc_for(root, path=None, *, allow_tree=True):
    """Use a project's own source before a machine default or a neighboring game."""
    from .project.config import load

    root = Path(root).expanduser().resolve()
    if path:
        return Path(path).expanduser()
    config = load(root)
    if config is None:
        return disc(allow_tree=allow_tree)
    record = config.get("source")
    if record and (allow_tree or record["kind"] == "image"):
        source = root / record["path"]
        if source.resolve() != source or not (
            source.is_file() if record["kind"] == "image" else source.is_dir()
        ):
            raise ValueError("The project disc is missing. Relink it or pass --disc.")
        return source
    if image := _configured("BOF3_DISC"):
        return image
    if allow_tree and (folder := _configured("BOF3_TREE")):
        return folder
    raise ValueError("Import a disc into this Studio project or pass --disc")
