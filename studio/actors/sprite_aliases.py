"""Manage byte-identical aliases within one generated sprite preview edition."""

import errno
import json
import os
import stat
from collections import Counter
from dataclasses import dataclass
from io import BytesIO
from uuid import uuid4

from PIL import Image


def publish(dest, data, original=None):
    """Replace a generated file. Never truncate an inode used by another frame."""
    temp = dest.with_name(f".{dest.name}.{uuid4().hex}.tmp")
    if original is not None:
        try:
            os.link(original, temp)
        except OSError as error:
            if data is None or error.errno not in (
                errno.EXDEV,
                errno.EMLINK,
                errno.EPERM,
                errno.ENOTSUP,
                errno.ENOSYS,
            ):
                raise
            original = None
    try:
        if original is None:
            with temp.open("xb") as file:
                file.write(data)
        temp.replace(dest)
    finally:
        temp.unlink(missing_ok=True)


def directory(path):
    if path.is_symlink() or not path.is_dir():
        raise ValueError(f"Expected a local generated directory at {path}")


def signature(info):
    return (
        info.st_dev,
        info.st_ino,
        info.st_size,
        info.st_mtime_ns,
        info.st_mode,
        info.st_uid,
        info.st_gid,
    )


@dataclass
class Audit:
    files: int = 0
    linked: int = 0
    candidates: int = 0
    variants: int = 0
    allocated: int = 0
    reclaimable: int = 0


def inspect_crop(layer, crop, report, plan, coverage):
    # A legacy edition may have been rendered in several projects and merged.
    # Batch-dependent model output can differ even for identical source crops.
    copies = {}
    seen = Counter()
    links = {}
    redirects = {}
    for path in crop.paths:
        dest = layer / path
        info = dest.lstat()
        if not stat.S_ISREG(info.st_mode):
            raise ValueError(f"Unexpected link or non-file at {dest}")
        key = signature(info)
        report.files += 1
        seen[key] += 1
        links[key] = info.st_nlink
        if seen[key] > 1:
            report.linked += 1
            if key in redirects:
                plan.append((*redirects[key], dest, key))
            continue
        data = dest.read_bytes()
        allocated = getattr(info, "st_blocks", 0) * 512 or len(data)
        report.allocated += allocated
        identity = (data, info.st_mode, info.st_uid, info.st_gid, info.st_dev)
        if identity not in copies:
            with Image.open(BytesIO(data), formats=["PNG"]) as image:
                if image.mode != "RGBA" or image.size != crop.size or image.is_animated:
                    raise ValueError(f"Invalid generated frame at {dest}")
                image.verify()
            if coverage is not None:
                with Image.open(BytesIO(data), formats=["PNG"]) as image:
                    if image.getchannel("A").tobytes() != coverage(crop).tobytes():
                        raise ValueError(f"Stale generated frame coverage at {dest}")
            copies[identity] = (dest, key)
            if len(copies) > 1:
                report.variants += 1
        else:
            report.reclaimable += allocated
            report.candidates += 1
            redirects[key] = copies[identity]
            plan.append((*copies[identity], dest, key))
    if seen != links:
        raise ValueError(
            f"Changed file or link outside this crop at {layer / crop.paths[0]}"
        )


def audit(layer, crops, manifest, *, apply=False, coverage=None):
    """Check all manifest paths before replacing any file in this edition."""
    if layer.parent.name != "sprite-editions" or layer.name != manifest["edition"]:
        raise ValueError(f"Expected a generated sprite edition at {layer}")
    directory(layer.parent)
    directory(layer)
    installed = layer / "manifest.json"
    if installed.is_symlink() or json.loads(installed.read_text()) != manifest:
        raise ValueError(f"Unexpected or incomplete manifest in {layer}")
    for folder in {p.parent for crop in crops.values() for p in crop.paths}:
        directory(layer / folder)
    report = Audit()
    plan = []
    for crop in crops.values():
        inspect_crop(layer, crop, report, plan, coverage)
    if apply:
        for original, before, dest, old in plan:
            if signature(original.lstat()) != before or signature(dest.lstat()) != old:
                raise ValueError(f"Frame changed during audit of {layer}")
            publish(dest, None, original)
    return report
