"""Write reproducible ZIP archives (and legacy PK4 aliases)."""

import functools
import os
import subprocess
import time
import zipfile
from datetime import UTC, datetime
from io import BytesIO
from pathlib import Path

_REPO_ROOT = Path(__file__).resolve().parent
PACK_EXT = ".zip"
PACK_SUFFIXES = (".zip", ".pk4")


def is_pack_file(path: Path) -> bool:
    return path.suffix.lower() in PACK_SUFFIXES


def iter_packs(directory: Path, prefix: str = "") -> list[Path]:
    if not directory.is_dir():
        return []
    return sorted(
        path
        for path in directory.iterdir()
        if path.is_file()
        and path.suffix.lower() in PACK_SUFFIXES
        and path.name.startswith(prefix)
    )


def resolve_pack(directory: Path, stem: str) -> Path:
    primary = directory / f"{stem}{PACK_EXT}"
    if primary.is_file():
        return primary
    legacy = directory / f"{stem}.pk4"
    if legacy.is_file():
        return legacy
    return primary


@functools.lru_cache(maxsize=1)
def _git_commit_epoch() -> int | None:
    try:
        output = subprocess.check_output(
            ["git", "-C", str(_REPO_ROOT), "log", "-1", "--format=%ct"],
            text=True,
            stderr=subprocess.DEVNULL,
        ).strip()
        return int(output)
    except (OSError, subprocess.SubprocessError, ValueError):
        return None


def _zip_date_time() -> tuple[int, int, int, int, int, int]:
    raw = os.environ.get("SOURCE_DATE_EPOCH")
    seconds = None
    if raw:
        try:
            seconds = int(raw)
        except ValueError:
            seconds = None
    if seconds is None:
        seconds = _git_commit_epoch()
    if seconds is None:
        seconds = int(time.time())
    moment = datetime.fromtimestamp(seconds, tz=UTC)
    if moment.year < 1980:
        moment = moment.replace(year=1980, month=1, day=1, hour=0, minute=0, second=0)
    return (
        moment.year,
        moment.month,
        moment.day,
        moment.hour,
        moment.minute,
        moment.second,
    )


_STORED_SUFFIXES = (
    ".png",
    ".jpg",
    ".jpeg",
    ".webp",
    ".gif",
    ".zip",
    ".gz",
    ".pk4",
    ".mp3",
    ".ogg",
)


def write_pack(pack: Path | BytesIO, entries: dict[str, bytes]) -> None:
    date_time = _zip_date_time()
    with zipfile.ZipFile(
        pack, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9
    ) as archive:
        for path, content in sorted(entries.items()):
            info = zipfile.ZipInfo(path, date_time=date_time)
            info.create_system = 3
            info.external_attr = 0o100644 << 16
            info.compress_type = (
                zipfile.ZIP_STORED
                if path.lower().endswith(_STORED_SUFFIXES)
                else zipfile.ZIP_DEFLATED
            )
            archive.writestr(info, content)
