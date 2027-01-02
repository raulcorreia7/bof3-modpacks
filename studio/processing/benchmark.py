"""Audit installed 4× outputs against native game artwork, without running a model."""

import argparse
import hashlib
import json
from collections import defaultdict, deque
from concurrent.futures import ProcessPoolExecutor
from dataclasses import dataclass
from io import BytesIO
from itertools import islice
from pathlib import Path
from zipfile import ZipFile

import numpy as np
from PIL import Image, ImageDraw, ImageFont

from pack_writer import resolve_pack

from ..paths import STUDIO_DIR, studio_root
from ..styles import EDITION_INFO, installed
from .networks import DEFAULT_MODELS, MODELS

# Keep small glyphs distinct from borders, paintings and full animation cels.
TEXTURES = {
    "lettering": ("lettering",),
    "icons": ("icons",),
    "menus": ("menus", "shop"),
    "title": ("title",),
    "portraits": ("portraits",),
    "map": ("map",),
    "terrain": ("terrain", "wide"),
    "fields": (
        "areas",
        "camp",
        "dauna",
        "glaus",
        "fieldviews",
        "journey",
        "landmarks",
        "mcneil",
        "steelpier",
        "steelshore",
        "woods",
    ),
    "battle": ("battle", "party"),
    "lighting": ("lighting",),
}
ACTORS = ("heroes", "forms", "enemies")
SPRITES = {"characters": ("plchar", "bplchar"), "enemies": ("enemy",)}
# Error budgets give the metrics interpretable relative scales. A score of one
# means one weighted budget of error, not a human preference probability.
BUDGET = {
    "cycle": 12,
    "chroma": 5,
    "shape": 0.10,
    "stroke": 0.25,
    "excursion": 2,
    "grid": 0.30,
}
WEIGHTS = {
    "type": (20, 10, 25, 30, 10, 5),
    "drawing": (20, 20, 25, 15, 10, 10),
    "surface": (25, 20, 10, 15, 15, 15),
}


def profile(family):
    if family in {"lettering", "icons", "menus"}:
        return "type"
    if family in {"characters", *ACTORS, "portraits", "battle", "lighting"}:
        return "drawing"
    return "surface"


@dataclass(frozen=True)
class Sample:
    name: str
    source: Image.Image
    sprite: bool

    def output(self, root, edition):
        if self.sprite:
            folder = (
                root / "frames"
                if edition == "bicubic"
                else root / "sprite-editions" / edition
            )
            with Image.open(folder / self.name) as im:
                return im.convert("RGBA")
        pack, key = self.name.split("/")
        path = resolve_pack(root / "editions" / edition / "packs", f"{edition}-{pack}")
        with ZipFile(path) as archive:
            return self.decode(archive, key)

    def decode(self, archive, key):
        with Image.open(BytesIO(archive.read("media/render/" + key))) as im:
            result = im.convert("RGBA")
        mask = "media/coverage/" + key
        if mask in archive.NameToInfo:
            with Image.open(BytesIO(archive.read(mask))) as alpha:
                if alpha.mode != "L" or alpha.size != result.size:
                    raise ValueError(f"Invalid coverage {archive.filename}/{key}")
                result.putalpha(alpha.point([0] * 128 + [255] * 128))
        else:
            result.putalpha(
                self.source.getchannel("A").resize(
                    result.size, Image.Resampling.NEAREST
                )
            )
        return result


def order(value):
    return hashlib.sha256(str(value).encode()).digest()


def candidates(root, family):
    """Stable round-robin across source groups, packs or sheet prefixes."""
    pools = defaultdict(list)
    sprite = family in SPRITES
    if sprite:
        for item in json.loads((root / "frames/index.json").read_text()):
            folder = item["folder"]
            prefix = folder.split("_")[0]
            if prefix not in SPRITES[family]:
                continue
            if Path(folder).name != folder or ".." in folder:
                raise ValueError(folder)
            bank, sheet = folder.rsplit("-", 1)
            location = root / "work/t2-prepared/sprites" / bank / (sheet + "_frames")
            # Several preparation frames are duplicate poses. Only the canonical
            # indexed filenames were rendered in every edition.
            doc = json.loads((root / "frames" / folder / "frames.json").read_text())
            names = {row["file"] for row in doc["frames"]}
            if any(
                not name.endswith(".png") or not name[:-4].isdigit() for name in names
            ):
                raise ValueError(f"Invalid frame name in {folder}")
            files = [location / name for name in names]
            if not files:
                raise ValueError(f"No prepared frames for {folder}")
            file = min(files, key=lambda p: order(folder + "/" + p.name))
            pools[prefix].append((folder + "/" + file.name, file))
    else:
        for group in TEXTURES[family]:
            for folder in sorted((root / "originals").glob(f"faithful-{group}-*")):
                pack = folder.name.removeprefix("faithful-")
                for file in folder.glob("*.png"):
                    pools[pack].append((pack + "/" + file.name, file))
    queue = deque(
        deque(sorted(pools[key], key=lambda item: order(item[0])))
        for key in sorted(pools, key=order)
    )
    seen = set()
    while queue:
        pool = queue.popleft()
        name, file = pool.popleft()
        if pool:
            queue.append(pool)
        with Image.open(file) as im:
            source = im.convert("RGBA")
        bounds = source.getbbox()
        if not bounds:
            continue
        if sprite:
            source = source.crop(bounds)
        data = np.asarray(source)
        visible = data[:, :, 3] > 0
        if visible.sum() < 4 or (
            visible.all() and np.ptp(data[:, :, :3], axis=(0, 1)).max() < 8
        ):
            continue
        key = (
            source.size,
            hashlib.sha256(data[visible].tobytes() + visible.tobytes()).digest(),
        )
        if key in seen:
            continue
        seen.add(key)
        yield Sample(name, source, sprite)


def cell_mean(data):
    h, w, c = data.shape
    return data.reshape(h // 4, 4, w // 4, 4, c).mean(axis=(1, 3))


def channels(image):
    rgba = np.asarray(image, dtype=np.float32)
    alpha = rgba[:, :, 3:] / 255
    return np.concatenate([rgba[:, :, :3] * alpha, rgba[:, :, 3:]], axis=2)


def luma_pair(data):
    # Evaluate the signed edge on both black and white, including silhouettes.
    y = np.einsum(
        "ijk,k->ij", data[:, :, :3], np.array([0.299, 0.587, 0.114], dtype=np.float32)
    )
    return np.stack((y, y + 255 - data[:, :, 3]), axis=2)


def edge_risks(reference, reduced, rendered):
    loss = energy = grid = variation = 0.0
    for axis in (0, 1):
        a, b = (np.diff(t, axis=axis) for t in (reference, reduced))
        strong = np.abs(a) >= 32
        loss += float(
            np.maximum(np.abs(a[strong]) - np.sign(a[strong]) * b[strong], 0)
            .clip(max=np.abs(a[strong]))
            .sum()
        )
        energy += float(np.abs(a[strong]).sum())
        gradients = np.abs(np.diff(rendered, axis=axis))
        grid += float(np.swapaxes(gradients, 0, axis)[3::4].sum())
        variation += float(gradients.sum())
    # One quarter of 4× output differences cross a native pixel boundary.
    return loss / max(energy, 1.0), max(0.0, (grid / max(variation, 1.0) - 0.25) / 0.75)


def local_detail(reference, rendered):
    """Compare rendered luma to legacy nearest and its 3×3 source envelope."""
    h, w, _ = reference.shape
    pad = np.pad(reference, ((1, 1), (1, 1), (0, 0)), mode="edge")
    regions = [pad[y : y + h, x : x + w] for y in range(3) for x in range(3)]
    low = np.minimum.reduce(regions)[:, None, :, None, :]
    high = np.maximum.reduce(regions)[:, None, :, None, :]
    pixels = rendered.reshape(h, 4, w, 4, 2)
    excess = np.abs(pixels - np.clip(pixels, low, high))
    legacy = reference[:, None, :, None, :]
    return {
        "excursion": float(excess.mean()),
        # Descriptive only. Changing an edge is not inherently an error.
        "change": float(np.abs(pixels - legacy).mean(dtype=np.float64)),
        # Allow half a thousandth for float32 rounding on an exact 8-level step.
        "halo_rate": float((excess > 8.0005).mean()),
    }


def measure(source, output):
    if output.size != (4 * source.width, 4 * source.height):
        raise ValueError(f"Expected 4× {source.size}, found {output.size}")
    x, y = channels(source), channels(output)
    z = cell_mean(y)
    d = z - x
    black = d[:, :, :3]
    white = black - d[:, :, 3:]
    cycle = float((np.abs(black).mean() + np.abs(white).mean()) / 2)
    # Opponent color errors, with invisible pixels carrying zero weight.
    delta_y = luma_pair(d)[:, :, 0]
    cb = (black[:, :, 2] - delta_y) * 0.564
    cr = (black[:, :, 0] - delta_y) * 0.713
    chroma = float(np.hypot(cb, cr).sum() / max(x[:, :, 3].sum() / 255, 1.0))
    a, b = x[:, :, 3] >= 128, z[:, :, 3] >= 128
    shape = float(np.logical_xor(a, b).sum() / max(np.logical_or(a, b).sum(), 1))
    native, down, high = map(luma_pair, (x, z, y))
    stroke, grid = edge_risks(native, down, high)
    return {
        "cycle": cycle,
        "chroma": chroma,
        "shape": shape,
        "stroke": stroke,
        **local_detail(native, high),
        "grid": grid,
    }


def score(metrics, family):
    return (
        sum(
            weight * metrics[name] / budget
            for weight, (name, budget) in zip(
                WEIGHTS[profile(family)], BUDGET.items(), strict=True
            )
        )
        / 100
    )


def ranking(rows, family):
    result = []
    reference = np.array([score(m, family) for m in rows.get("bicubic", [])])
    for edition, samples in rows.items():
        scores = np.array([score(m, family) for m in samples])
        row = {
            "edition": edition,
            "risk": round(float(np.mean(scores)), 5),
            "p90": round(float(np.percentile(scores, 90)), 5),
            **{
                name: round(float(np.mean([m[name] for m in samples])), 5)
                for name in (*BUDGET, "change", "halo_rate")
            },
        }
        if reference.size:
            delta = scores - reference
            row["bicubic_delta_quartiles"] = (
                np.percentile(delta, [25, 50, 75]).round(5).tolist()
            )
        result.append(row)
    return sorted(result, key=lambda r: r["risk"])


def tile(sample, root, edition, width, height):
    if edition:
        image = sample.output(root, edition)
    else:
        w, h = sample.source.size
        image = sample.source.resize((w * 4, h * 4), Image.Resampling.NEAREST)
    scale = min(width / image.width, height / image.height)
    if scale >= 1:
        scale = int(scale)
    size = tuple(max(1, round(v * scale)) for v in image.size)
    return image.resize(
        size, Image.Resampling.NEAREST if scale >= 1 else Image.Resampling.LANCZOS
    )


def label_font():
    try:
        return ImageFont.truetype("DejaVuSans.ttf", 14)
    except OSError:
        return ImageFont.load_default()


def contact(samples, root, editions, path):
    # All editions for one case, or a smaller shortlist for the held cohort.
    columns, width, height = (
        (5, 225, 198) if len(samples) == 1 else (len(editions) + 1, 152, 130)
    )
    block = 36 + ((len(editions) + columns) // columns) * height
    sheet = Image.new("RGB", (columns * width, block * len(samples)), "#0e1419")
    draw = ImageDraw.Draw(sheet)
    font = label_font()
    for n, sample in enumerate(samples):
        top = n * block
        draw.text(
            (10, top + 9),
            f"{sample.name}    {sample.source.width} × {sample.source.height} native",
            font=font,
            fill="#9de5c4",
        )
        for i, edition in enumerate([None, *editions]):
            x, y = i % columns * width, top + 36 + i // columns * height
            draw.rectangle((x + 3, y, x + width - 4, y + height - 5), fill="#222f38")
            label = EDITION_INFO[edition]["label"] if edition else "Source · nearest"
            draw.text((x + 10, y + 6), label, font=font, fill="#f0f3f5")
            image = tile(sample, root, edition, width - 20, height - 44)
            sheet.paste(
                image,
                (
                    x + (width - image.width) // 2,
                    y + 26 + (height - 34 - image.height) // 2,
                ),
                image,
            )
    sheet.save(path)


def audit(root, out, family, editions, count):
    samples = list(islice(candidates(root, family), count))
    if len(samples) < 4:
        raise ValueError(f"Need four distinct non-empty {family} samples")
    rows = {e: [] for e in editions}
    fingerprints = {e: hashlib.sha256() for e in editions}
    sources = hashlib.sha256()
    for sample in samples:
        sources.update(sample.source.tobytes())
        for edition in editions:
            image = sample.output(root, edition)
            fingerprints[edition].update(image.tobytes())
            rows[edition].append(measure(sample.source, image))
    return report(root, out, family, samples, rows, sources, fingerprints)


def actor_payload(archive, key):
    mask = f"media/coverage/{key}.png"
    return (
        archive.read(f"media/render/{key}.png"),
        archive.read(mask) if mask in archive.NameToInfo else None,
    )


def actor_pack(job):
    """Reuse a score only after proving visible inputs and shipped PNGs match."""
    root, pack, aliases, editions = job
    inputs = []
    for _, keys in aliases:
        path = root / "originals" / ("faithful-" + pack) / (keys[0] + ".png")
        with Image.open(path) as image:
            source = image.convert("RGBA")
        for key in keys[1:]:
            other = path.with_name(key + ".png")
            if not other.samefile(path) and other.read_bytes() != path.read_bytes():
                raise ValueError(f"Different native actor aliases for {key}")
        inputs.append(Sample(pack + "/" + path.name, source, False))
    rows = {}
    for edition in editions:
        path = resolve_pack(root / "editions" / edition / "packs", f"{edition}-{pack}")
        digest = hashlib.sha256()
        values = []
        with ZipFile(path) as archive:
            for sample, (_, keys) in zip(inputs, aliases, strict=True):
                if len(keys) > 1:
                    image = actor_payload(archive, keys[0])
                    for key in keys[1:]:
                        if actor_payload(archive, key) != image:
                            raise ValueError(
                                f"Different actor alias in {path.name} for {key}"
                            )
                output = sample.decode(archive, keys[0] + ".png")
                digest.update(output.tobytes())
                values.append(measure(sample.source, output))
        rows[edition] = (digest.digest(), values)
    return inputs, rows


def audit_actors(root, out, family, editions, workers):
    plan = json.loads((root / "plan.json").read_text())["packs"]
    jobs = [
        (root, pack, aliases, editions)
        for pack, aliases in plan.items()
        if pack.startswith(family + "-")
    ]
    counts = sum(len(keys) for _, _, rows, _ in jobs for _, keys in rows)
    rows = {e: [] for e in editions}
    fingerprints = {e: hashlib.sha256() for e in editions}
    sources = hashlib.sha256()
    samples = []
    with ProcessPoolExecutor(workers) as pool:
        for inputs, batch in pool.map(actor_pack, jobs):
            samples.extend(inputs)
            for sample in inputs:
                sources.update(sample.source.tobytes())
            for edition, (digest, values) in batch.items():
                rows[edition].extend(values)
                fingerprints[edition].update(digest)
    if len(samples) < 4:
        raise ValueError(f"Need four distinct {family} cells")
    return report(root, out, family, samples, rows, sources, fingerprints, counts)


def report(root, out, family, samples, rows, sources, fingerprints, keys=None):
    editions = list(rows)
    # Pick the cohort before inspecting outcomes. Report its rankings independently.
    holdout = [i for i in range(len(samples)) if i % 4 == 0]
    selection = [i for i in range(len(samples)) if i % 4 != 0]

    def rank(indices):
        return ranking(
            {e: [metrics[i] for i in indices] for e, metrics in rows.items()}, family
        )

    result = {
        "profile": profile(family),
        "samples": [s.name for s in samples],
        "held_indices": holdout,
        "source_sha256": sources.hexdigest(),
        "rgba_sha256": {k: v.hexdigest() for k, v in fingerprints.items()},
        "selection": rank(selection),
        "held": rank(holdout),
    }
    focus = [e for e in ("revamp", "rework") if e in editions] or editions
    examples = {
        "held": holdout[0],
        "stress": max(
            selection,
            key=lambda i: max(score(rows[e][i], family) for e in focus),
        ),
    }
    result["examples"] = examples
    review = holdout
    if keys and len(holdout) > 12:
        review = [holdout[i] for i in np.linspace(0, len(holdout) - 1, 12, dtype=int)]
    if keys:
        result["render_keys"] = keys
        result["held_count"] = len(holdout)
        result["unique_cells"] = len(samples)
        result["samples"] = {i: samples[i].name for i in [*review, examples["stress"]]}
        del result["held_indices"]
        result["review_indices"] = review
        result["digest_mode"] = (
            "plan order, SHA-256 of concatenated per-pack output digests"
        )
    for name, i in examples.items():
        contact([samples[i]], root, editions, out / f"{family}-{name}.png")
    chosen = result["selection"][0]["edition"]
    fixed = ["bicubic", "revamp", "rework", chosen, "esrgan", "ultralite"]
    shortlist = list(dict.fromkeys(e for e in fixed if e in editions))
    contact([samples[i] for i in review], root, shortlist, out / f"{family}-review.png")
    (out / f"{family}.json").write_text(
        json.dumps(result, separators=(",", ":"), allow_nan=False) + "\n"
    )
    return {
        **({"render_keys": keys} if keys else {}),
        "count": len(samples),
        "held_count": len(holdout),
        "selection": [r["edition"] for r in result["selection"]],
        "held": [r["edition"] for r in result["held"]],
    }


def nearest_glyph(image, glyphs):
    """Compare native-scale contrast patterns for one typeface, with ties explicit."""
    reduced = cell_mean(channels(image))
    pair = luma_pair(reduced)
    distances = {
        char: float(np.mean(np.abs(pair - template)))
        for char, template in glyphs.items()
    }
    best = min(distances.values())
    return sorted(
        char for char, distance in distances.items() if abs(distance - best) < 1e-5
    )


def glyph_sheet(cases, root, out, editions, changed):
    columns = [
        None,
        *[e for e in ("revamp", "rework", "ink", "bicubic") if e in editions],
    ]
    sheet = Image.new("RGB", (5 * 234, 42 + ((len(cases) + 4) // 5) * 92), "#0e1419")
    draw = ImageDraw.Draw(sheet)
    font = label_font()
    draw.text(
        (10, 12),
        "    /    ".join(["Source", *columns[1:]])
        + "       ·       amber flags nearest-template changes",
        fill="#9de5c4",
        font=font,
    )
    alerts = {entry[-1] for edition in columns[1:] for entry in changed[edition]}
    for i, ((face, char), sample) in enumerate(sorted(cases.items())):
        x, y = (i % 5) * 234, 42 + (i // 5) * 92
        draw.rectangle((x + 3, y, x + 230, y + 87), fill="#222f38")
        draw.text(
            (x + 9, y + 5),
            f"{face}     {char}",
            font=font,
            fill="#ffd18c" if sample.name in alerts else "#edf5f5",
        )
        for j, edition in enumerate(columns):
            image = tile(sample, root, edition, 40, 52)
            sheet.paste(
                image,
                (
                    x + 6 + j * 44 + (40 - image.width) // 2,
                    y + 26 + (52 - image.height) // 2,
                ),
                image,
            )
    sheet.save(out / "glyphs-review.png")


def audit_glyphs(root, out, editions):
    """Descriptive confusion check using only unambiguous whole atlas cells."""
    from ..artwork.typeface import cells

    fonts = root / "work/t2-prepared/ui/fonts"
    if not (fonts / "sheet.png").is_file():
        return None
    references = defaultdict(list)
    templates = defaultdict(dict)
    for (face, char), image in cells(fonts):
        if image.getbbox():
            references[(image.size, image.tobytes())].append((face, char))
            templates[face, image.size][char] = luma_pair(channels(image))
    counts = defaultdict(int)
    cases = {}
    for file in sorted((root / "originals").glob("faithful-lettering-*/*.png")):
        with Image.open(file) as im:
            source = im.convert("RGBA")
        matches = references.get((source.size, source.tobytes()), [])
        if len(matches) == 1:
            name = file.parent.name.removeprefix("faithful-") + "/" + file.name
            cases.setdefault(matches[0], Sample(name, source, False))
    if not cases:
        return None
    changed = {e: [] for e in editions}
    rendered = defaultdict(list)
    for (face, char), sample in sorted(cases.items()):
        counts[face] += 1
        for edition in editions:
            image = sample.output(root, edition)
            signature = hashlib.sha256(channels(image).tobytes()).digest()
            rendered[(edition, face, image.size, signature)].append(char)
            winners = nearest_glyph(image, templates[face, sample.source.size])
            if winners != [char]:
                changed[edition].append([face, char, winners, sample.name])
    collisions = [
        [edition, face, chars]
        for (edition, face, _, _), chars in rendered.items()
        if len(chars) > 1
    ]
    result = {
        "tested": len(cases),
        "faces": dict(counts),
        "changed_or_tied": changed,
        "identical_outputs": collisions,
    }
    glyph_sheet(cases, root, out, editions, changed)
    (out / "glyphs.json").write_text(
        json.dumps(result, ensure_ascii=False, separators=(",", ":")) + "\n",
        encoding="utf-8",
    )
    return {
        "tested": len(cases),
        "changed_or_tied": {e: len(rows) for e, rows in changed.items()},
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=studio_root())
    parser.add_argument(
        "--output",
        type=Path,
        default=STUDIO_DIR.parent / "build/validation/model-study",
    )
    parser.add_argument("--count", type=int, default=48)
    parser.add_argument(
        "--actor-stage",
        type=Path,
        help="Measure all staged actor keys, deduplicating identical STP pairs",
    )
    parser.add_argument(
        "--workers", type=int, default=4, help="Parallel actor pack readers"
    )
    parser.add_argument(
        "--models",
        type=Path,
        default=DEFAULT_MODELS,
        help="Optionally fingerprint currently available model files. No inference.",
    )
    parser.add_argument("--family", choices=(*TEXTURES, *SPRITES), action="append")
    args = parser.parse_args()
    root = args.root.resolve()
    out = args.output.resolve()
    if args.count < 4 or out.is_relative_to(root):
        parser.error("Use --count >= 4 and a separate output directory")
    if args.actor_stage:
        if args.family or args.workers < 1:
            parser.error(
                "Use --actor-stage without --family and with positive --workers"
            )
        root = args.actor_stage.resolve()
    editions = installed(root)
    if not editions:
        parser.error("No installed editions found")
    out.mkdir(parents=True, exist_ok=True)
    summary = {
        "version": 1,
        "max_samples_per_family": args.count,
        "budget": BUDGET,
        "weights": WEIGHTS,
        "models": {e: MODELS[e] for e in editions if e in MODELS},
        "families": {},
    }
    current = {}
    for edition, filename in summary["models"].items():
        model_path = args.models / filename
        if model_path.is_file():
            with model_path.open("rb") as stream:
                current[edition] = hashlib.file_digest(stream, "sha256").hexdigest()
    summary["local_weight_sha256"] = current
    if args.actor_stage:
        summary.pop("max_samples_per_family")
        summary["scope"] = "actor cells"
    for family in ACTORS if args.actor_stage else args.family or [*TEXTURES, *SPRITES]:
        info = (
            audit_actors(root, out, family, editions, args.workers)
            if args.actor_stage
            else audit(root, out, family, editions, args.count)
        )
        summary["families"][family] = info
        print(
            f"{family:12} {info['count']:2} held {info['held_count']:2}    {' '.join(info['selection'][:3])}    {' '.join(info['held'][:3])}",
            flush=True,
        )
    if "lettering" in summary["families"]:
        summary["glyphs"] = audit_glyphs(root, out, editions)
    (out / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")


if __name__ == "__main__":
    main()
