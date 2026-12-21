"""Compact transient VRAM reads without conflating them with editable render keys."""

from collections import defaultdict
from dataclasses import dataclass
from typing import NamedTuple

import numpy as np

from texture_pack import capture_key


class Sample(NamedTuple):
    key: str
    x: int
    y: int
    pixels: np.ndarray

    @property
    def width(self):
        return self.pixels.shape[1]

    @property
    def height(self):
        return self.pixels.shape[0]


@dataclass
class Sheet:
    pixels: np.ndarray
    regions: list[dict]


class Pages:
    def __init__(self):
        self.samples = defaultdict(dict)
        self.indices = {}

    def add(self, page, clut, key, box, path):
        """Temporary negative IDs cannot alias ordinary texture indices."""
        x, y, w, h = box
        identity = (page, clut, key, x, y)
        if identity in self.indices:
            return self.indices[identity]
        data = path.read_bytes()
        if (
            w == 0
            or h == 0
            or x + w > 256
            or y + h > 256
            or len(data) != w * h * 4
            or capture_key(w, h, data) != key
        ):
            raise ValueError(f"GPU sample mismatch {key}")
        index = -1 - len(self.indices)
        self.indices[identity] = index
        pixels = np.frombuffer(data, "<u4").reshape(h, w)
        self.samples[page, clut][index] = Sample(key, x, y, pixels)
        return index

    def bind(self, frames, publish):
        if not self.indices:
            return
        placements = {}
        for (page, clut), samples in self.samples.items():
            for sheet, offsets in pack(samples):
                index = publish(page, clut, sheet)
                for source, x, y in offsets:
                    placements[source] = (index, x, y)
        for frame in frames:
            for draw in frame:
                target = placements.get(draw["texture"])
                if target is None:
                    continue
                draw["texture"], dx, dy = target
                draw["vertices"] = [
                    (x, y, u + dx, v + dy, r, g, b)
                    for x, y, u, v, r, g, b in draw["vertices"]
                ]


def contains(outer, inner):
    """Reuse a larger sample only if all four channels at this origin agree."""
    dx, dy = inner.x - outer.x, inner.y - outer.y
    if (
        dx < 0
        or dy < 0
        or dx + inner.width > outer.width
        or dy + inner.height > outer.height
    ):
        return False
    return np.array_equal(
        outer.pixels[dy : dy + inner.height, dx : dx + inner.width], inner.pixels
    )


def unique(samples):
    owners = {}
    aliases = defaultdict(list)
    by_key = {}
    for index, tile in sorted(samples.items(), key=lambda pair: -pair[1].pixels.size):
        match = by_key.get(tile.key)
        if match and np.array_equal(tile.pixels, samples[match[0]].pixels):
            offset = match[1]
        else:
            owner = next(
                (i for i, outer in owners.items() if contains(outer, tile)), index
            )
            if owner == index:
                owners[index] = tile
            offset = (owner, tile.x - owners[owner].x, tile.y - owners[owner].y)
            by_key[tile.key] = index, offset
        owner, x, y = offset
        aliases[owner].append((index, x, y))
    return owners, aliases


def pack(samples):
    """Use bounded shelves with one texel of guard space for edge sampling."""
    owners, aliases = unique(samples)
    pending = sorted(owners, key=lambda i: (-owners[i].height, -owners[i].width))
    while pending:
        pixels = np.zeros((512, 1024), dtype="<u4")
        regions, offsets, shelves, rest = [], [], [], []
        bottom = right = 0
        for index in pending:
            tile = owners[index]
            w, h = tile.width + 2, tile.height + 2
            shelf = next((s for s in shelves if s[0] + w <= 1024), None)
            if shelf is None:
                if bottom + h > 512:
                    rest.append(index)
                    continue
                shelf = [0, bottom]
                shelves.append(shelf)
                bottom += h
            x, y = shelf
            shelf[0] += w
            right = max(right, x + w)
            pixels[y : y + h, x : x + w] = np.pad(tile.pixels, 1, mode="edge")
            for source, dx, dy in aliases[index]:
                tx, ty = x + dx + 1, y + dy + 1
                offsets.append((source, tx, ty))
                sample = samples[source]
                regions.append(
                    {
                        "key": sample.key,
                        "origin": [sample.x, sample.y],
                        "offset": [tx, ty],
                    }
                )
        yield Sheet(pixels[:bottom, :right], regions), offsets
        pending = rest
