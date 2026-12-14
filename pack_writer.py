"""Write reproducible ZIP and PK4 archives."""

import zipfile
from io import BytesIO
from pathlib import Path


def write_pack(pack: Path | BytesIO, entries: dict[str, bytes]) -> None:
    with zipfile.ZipFile(pack, "w") as archive:
        for path, content in sorted(entries.items()):
            info = zipfile.ZipInfo(path)
            info.create_system = 3
            info.external_attr = 0o100644 << 16
            archive.writestr(info, content)
