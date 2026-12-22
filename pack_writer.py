"""Write reproducible ZIP and PK4 archives."""

import zipfile
from io import BytesIO
from pathlib import Path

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
    with zipfile.ZipFile(
        pack, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9
    ) as archive:
        for path, content in sorted(entries.items()):
            info = zipfile.ZipInfo(path)
            info.create_system = 3
            info.external_attr = 0o100644 << 16
            info.compress_type = (
                zipfile.ZIP_STORED
                if path.lower().endswith(_STORED_SUFFIXES)
                else zipfile.ZIP_DEFLATED
            )
            archive.writestr(info, content)
