"""Compile hero anchor offsets against the original animation step clock.

A track is sampled offline. The renderer never advances the animation or
writes to the actor. Identical source sections share an identity across discs.
"""

import struct
from io import BytesIO

from pack_writer import write_pack

MAX_SAMPLES = 65536
MAX_OFFSET = 32
PATH = "media/motion/offsets.v1"


def update(key, data):
    """Match core::Fnv1a64Update in Enhanced."""
    for byte in data:
        key = ((key ^ byte) * 1099511628211) & 0xFFFFFFFFFFFFFFFF
    return key


def interpolate(frames, ticks, loop):
    """Rescale authored milliseconds onto the finite native clip in game ticks."""
    total = sum(frame["duration"] for frame in frames)
    start = index = 0
    for tick in range(ticks):
        phase = tick * total
        while phase >= start + frames[index]["duration"] * ticks:
            start += frames[index]["duration"] * ticks
            index += 1
        a = frames[index]
        b = frames[index + 1 if index + 1 < len(frames) else loop]
        mix = (phase - start) / (a["duration"] * ticks)
        yield tuple(round(a[k] + (b[k] - a[k]) * mix) for k in ("dx", "dy"))


def samples(source, index, timeline, bank):
    raw = source.section
    clip = source.hero["animations"][index]
    end = struct.unpack_from("<I", raw, 12)[0]
    entry = source.scripts + 2 * clip["animation"]
    if not source.scripts <= entry <= end - 2:
        return None
    relative = struct.unpack_from("<H", raw, entry)[0]
    script = raw[source.scripts + relative : end]
    steps = clip["steps"]
    frames = timeline["frames"]
    loop = timeline["loopFrom"]
    if (
        len(script) < 2
        or len(script) < 2 + 2 * script[1]
        or len(frames) != len(steps)
        or not 0 <= loop < len(frames)
        or any(max(abs(f["dx"]), abs(f["dy"])) > MAX_OFFSET for f in frames)
        or any(not 0 <= step < script[1] for step in steps)
    ):
        return None
    delays = [script[2 + 2 * i] for i in steps]
    if any(not 1 <= delay < 128 for delay in delays):
        return None
    key = update(bank, struct.pack("<H", relative))
    points = interpolate(frames, sum(delays), loop)
    result = {}
    for step, delay in zip(steps, delays, strict=True):
        for remaining in range(delay, 0, -1):
            result[update(key, bytes([step, remaining]))] = next(points)
    return result if len(result) == sum(delays) else None


class Tracks:
    """One optional pack per project. Conflicting aliases are excluded."""

    def __init__(self):
        self.last = self.bank = None
        self.entries = {}
        self.conflicts = set()

    def add(self, source, index, timeline):
        if not any(f["dx"] or f["dy"] for f in timeline["frames"]):
            return
        timeline["motion"] = "unsupported"
        if not source.hero:
            return
        if source is not self.last:
            if len(source.section) < 16:
                return
            end = struct.unpack_from("<I", source.section, 12)[0]
            if not source.scripts < end <= min(262144, len(source.section)):
                return
            self.bank = update(14695981039346656037, source.section[:end])
            self.last = source
        track = samples(source, index, timeline, self.bank)
        if not track or not any(point != (0, 0) for point in track.values()):
            return
        first = next(iter(track))
        if first in self.conflicts or (
            first in self.entries and self.entries[first][0] != track
        ):
            self.conflicts.add(first)
            for item in self.entries.pop(first, (None, []))[1]:
                item["motion"] = "conflict"
            timeline["motion"] = "conflict"
            return
        timeline["motion"] = "exported"
        self.entries.setdefault(first, (track, []))[1].append(timeline)

    def files(self):
        points = {
            k: v
            for track, _ in self.entries.values()
            for k, v in track.items()
            if v != (0, 0)
        }
        if not points or len(points) > MAX_SAMPLES:
            for _, timelines in self.entries.values():
                for item in timelines:
                    item["motion"] = "unsupported"
            return {}
        raw = b"".join(struct.pack("<Qbb", k, *v) for k, v in sorted(points.items()))
        target = BytesIO()
        write_pack(target, {PATH: raw})
        return {"motion/offsets.pk4": target.getvalue()}
