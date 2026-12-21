"""Publish and compare a group of captures that share one reference frame."""

import hashlib
import json
import re
import tempfile
from io import BytesIO
from pathlib import Path

from PIL import Image, ImageChops

from ..project.regroup import publish


def pixels(path):
    with Image.open(path) as image:
        return image.convert("RGB")


def metrics(first, second):
    if first.size != second.size:
        raise ValueError(
            f"Different sizes for the pair: {first.size} and {second.size}"
        )
    r, g, blue = ImageChops.difference(first, second).split()
    hist = ImageChops.lighter(ImageChops.lighter(r, g), blue).histogram()
    total = sum(hist)
    return (
        round(100 * (total - hist[0]) / total, 4),
        max(i for i, count in enumerate(hist) if count),
        not second.getbbox(),
    )


def compare(first, second):
    return metrics(pixels(first), pixels(second))


def enlarge(data, path, output):
    with Image.open(BytesIO(data), formats=("PNG",)) as source:
        if source.size != (320, 240) or not source.convert("RGB").getbbox():
            raise ValueError(f"Expected a visible 320×240 frame in {path}")
        source.resize((1280, 960), Image.Resampling.NEAREST).save(output)


def digest(path):
    if path.is_symlink():
        raise ValueError(f"Expected a local capture at {path}")
    if not path.exists():
        return None
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def prepare(source, target, stage, native, old):
    data = source.read_bytes()
    original = hashlib.sha256(data).hexdigest()
    signature = ("nearest4-v1:" if native else "copy:") + original
    current = digest(target)
    if current and current == old.get("output") and signature == old.get("input"):
        return target, old, current

    change = stage / target.name
    if native:
        enlarge(data, source, change)
        expected = digest(change)
    else:
        expected = original
        if current != expected:
            change.write_bytes(data)
    if current and current not in (expected, old.get("output")):
        raise FileExistsError(
            f"Preserving edited preview {target}. Move it aside to refresh."
        )
    path = target if current == expected else change
    return path, {"input": signature, "output": expected}, current


def measure(frames, checks, control):
    baseline = checks[control]["output"]
    reference = None
    result = {}
    for name, path in frames.items():
        check = checks[name]
        if name == control:
            result[name] = (0.0, 0, False)
        elif check.get("control") == baseline:
            result[name] = tuple(check["metrics"])
        else:
            if reference is None:
                reference = pixels(frames[control])
            result[name] = metrics(reference, pixels(path))
            check.update(control=baseline, metrics=result[name])
    return result


def encode(records):
    return json.dumps(records, sort_keys=True, separators=(",", ":")).encode()


def previous(receipt):
    if receipt.is_symlink():
        raise ValueError(f"Expected a local receipt at {receipt}")
    if not receipt.exists():
        return {}, None
    raw = receipt.read_bytes()
    stamp = json.loads(raw)
    if (
        not isinstance(stamp, dict)
        or stamp.get("version") != 1
        or not isinstance(stamp.get("frames"), dict)
        or stamp.get("sha256") != hashlib.sha256(encode(stamp["frames"])).hexdigest()
    ):
        raise ValueError(f"Invalid frame receipt at {receipt}")
    return stamp["frames"], hashlib.sha256(raw).hexdigest()


def stage_group(folder, group, sources, control, native=()):
    """Cache only pixel measurements. Callers must still validate the replay and its timeline."""
    if not all(re.fullmatch(r"[a-z0-9_-]+", name) for name in (*sources, str(group))):
        raise ValueError("Invalid scene capture group")
    if control not in sources:
        raise ValueError(f"Missing control for scene group {group}")
    if folder.resolve() != folder.absolute():
        raise ValueError(f"Expected a local capture folder at {folder}")
    folder.mkdir(parents=True, exist_ok=True)
    receipt = folder / f".frames-{group}.json"
    records, start = previous(receipt)
    frames, checks, updates = {}, {}, {}
    with tempfile.TemporaryDirectory(dir=folder) as temp:
        stage = Path(temp)
        for name, source in sources.items():
            dest = folder / f"{name}.png"
            frame, check, current = prepare(
                source, dest, stage, name in native, records.get(name, {})
            )
            if frame != dest:
                updates[dest] = current
            frames[name], checks[name] = frame, check

        result = measure(frames, checks, control)
        records.update(checks)
        checksum = hashlib.sha256(encode(records)).hexdigest()
        new = encode({"version": 1, "frames": records, "sha256": checksum})
        if hashlib.sha256(new).hexdigest() != start:
            (stage / receipt.name).write_bytes(new)
            updates[receipt] = start
        for path, expected in updates.items():
            if digest(path) != expected:
                raise ValueError(f"Another refresh changed {path}")
        publish(folder, stage, updates, ())
    return result
