#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-MITNC-1.0
"""Deterministic companion brightmap generator driven by schema = 1 TOML rules.

Generates linear emissive companion PNGs (`<stem>_e.png` or `<stem>_brightmap.png`)
from user-extracted or artist-authored PNG directories, optional side-by-side preview
contact sheets (`source | brightmap | additive preview`), and optional deterministic
`schema = 1` `.zip` archives via `pack_writer.write_pack`.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import re
import sys
import tomllib
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from pack_writer import write_pack
from tools.modernize_assets import (
    add_pack_cli_args,
    albedo_sources,
    asset_class_for,
    clamp01,
    clamp_byte,
    classify_material,
    companion_paths,
    emission_mask,
    encode_png,
    format_pack_header_toml,
    generate_pbr_maps,
    load_rgba,
    luma_grid,
    render_key,
    rgb_to_hsv,
    rgba_sha256,
    srgb_to_linear,
    toml_str,
)

DEFAULT_RULES_INDEX = ROOT / "packs" / "brightmaps" / "brightmaps.toml"
SUPPORTED_SUFFIXES = ("_e", "_brightmap")
TOKEN_SEP_RE = re.compile(r"[^a-z0-9]+")


@dataclass(frozen=True)
class BrightmapProtection:
    alpha_cutoff: int = 64
    ui_flat_white_luma: float = 0.85
    ui_flat_white_max_sat: float = 0.14
    ui_neutral_region_sat: float = 0.12
    ui_neutral_coverage: float = 0.90
    ui_bright_neutral_coverage: float = 0.15
    hdr_gain_min: float = 0.0
    hdr_gain_max: float = 4.0
    default_hdr_gain: float = 1.0
    excluded_keywords: tuple[str, ...] = ()


@dataclass(frozen=True)
class BrightmapRule:
    id: str
    name: str
    profile: str
    keywords: tuple[str, ...]
    hue_ranges: tuple[tuple[float, float], ...]
    min_saturation: float
    min_luma: float
    min_alpha: int
    gain: float
    tint_rgb: str
    softness: float
    auto_spectral: bool


@dataclass(frozen=True)
class BrightmapConfig:
    index_path: Path
    rule_files: tuple[Path, ...]
    mapping_path: Path | None
    protection: BrightmapProtection
    rules: tuple[BrightmapRule, ...]
    excluded_spells: tuple[str, ...]


@dataclass(frozen=True)
class BrightmapResult:
    source: str
    output: str
    key: str
    sha256: str
    width: int
    height: int
    status: str
    matched_rules: tuple[str, ...]
    effective_gain: float
    lit_pixels: int
    total_pixels: int
    normal_output: str | None = None
    orm_output: str | None = None
    material_class: str | None = None


def _normalize_token_text(text: str) -> str:
    return TOKEN_SEP_RE.sub("_", text.lower()).strip("_")


def _matches_keyword(normalized_stem: str, keyword: str) -> bool:
    norm_kw = _normalize_token_text(keyword)
    if not norm_kw:
        return False
    return (
        re.search(rf"(?:^|_){re.escape(norm_kw)}(?:_|$)", normalized_stem) is not None
    )


def clamp_hdr_gain(value: float, protection: BrightmapProtection) -> float:
    if not math.isfinite(value):
        raise ValueError(f"HDR emissive gain must be finite, got {value!r}")
    return max(protection.hdr_gain_min, min(protection.hdr_gain_max, value))


def load_brightmap_config(index_path: Path = DEFAULT_RULES_INDEX) -> BrightmapConfig:
    if not index_path.is_file():
        raise FileNotFoundError(f"Brightmap rules index not found: {index_path}")
    data = tomllib.loads(index_path.read_text(encoding="utf-8"))
    if data.get("schema") != 1:
        raise ValueError(f"Expected schema = 1 in {index_path}")

    prot_raw = data.get("protection", {})
    protection = BrightmapProtection(
        alpha_cutoff=int(prot_raw.get("alpha_cutoff", 64)),
        ui_flat_white_luma=float(prot_raw.get("ui_flat_white_luma", 0.85)),
        ui_flat_white_max_sat=float(prot_raw.get("ui_flat_white_max_sat", 0.14)),
        ui_neutral_region_sat=float(prot_raw.get("ui_neutral_region_sat", 0.12)),
        ui_neutral_coverage=float(prot_raw.get("ui_neutral_coverage", 0.90)),
        ui_bright_neutral_coverage=float(
            prot_raw.get("ui_bright_neutral_coverage", 0.15)
        ),
        hdr_gain_min=float(prot_raw.get("hdr_gain_min", 0.0)),
        hdr_gain_max=float(prot_raw.get("hdr_gain_max", 4.0)),
        default_hdr_gain=float(prot_raw.get("default_hdr_gain", 1.0)),
        excluded_keywords=tuple(prot_raw.get("excluded_keywords", ())),
    )

    rules: list[BrightmapRule] = []
    rule_files: list[Path] = []
    excluded_spells: list[str] = []
    base_dir = index_path.parent
    for entry in data.get("rule_files", ()):
        rel = entry["file"]
        rule_path = base_dir / rel
        rule_files.append(rule_path)
        doc = tomllib.loads(rule_path.read_text(encoding="utf-8"))
        if doc.get("schema") != 1:
            raise ValueError(f"Expected schema = 1 in {rule_path}")
        for raw in doc.get("rules", ()):
            hue_ranges = tuple(
                (float(lo), float(hi)) for lo, hi in raw.get("hue_ranges", ())
            )
            rules.append(
                BrightmapRule(
                    id=str(raw["id"]),
                    name=str(raw["name"]),
                    profile=str(raw.get("profile", "default")),
                    keywords=tuple(str(k) for k in raw.get("keywords", ())),
                    hue_ranges=hue_ranges,
                    min_saturation=float(raw["min_saturation"]),
                    min_luma=float(raw["min_luma"]),
                    min_alpha=int(raw.get("min_alpha", protection.alpha_cutoff)),
                    gain=float(raw.get("gain", 1.0)),
                    tint_rgb=str(raw["tint_rgb"]),
                    softness=float(raw.get("softness", 0.35)),
                    auto_spectral=bool(raw.get("auto_spectral", False)),
                )
            )
        for excl in doc.get("exclusions", ()):
            excluded_spells.extend(str(s) for s in excl.get("spells", ()))

    mapping_rel = data.get("mapping")
    mapping_path = (base_dir / str(mapping_rel)) if mapping_rel else None
    if mapping_path is not None:
        mapping = tomllib.loads(mapping_path.read_text(encoding="utf-8"))
        known = {rule.id for rule in rules}
        for area in mapping["areas"]:
            if not (
                area["emitter_profile"]
                and area["occluder_profile"]
                and area["emitter_colors"]
                and area["brightmap_rules"]
                and set(area["brightmap_rules"]) <= known
                and 0 <= area["shadow_strength"] <= 1
                and 0 <= area["shadow_softness"] <= 1
                and 0 < area["hdr_gain_budget"] <= protection.hdr_gain_max
            ):
                raise ValueError(f"Invalid lighting or shadow profile: {area['id']}")

    return BrightmapConfig(
        index_path=index_path,
        rule_files=tuple(rule_files),
        mapping_path=mapping_path,
        protection=protection,
        rules=tuple(rules),
        excluded_spells=tuple(excluded_spells),
    )


def select_rules(
    rel_path: str, config: BrightmapConfig
) -> tuple[str, tuple[BrightmapRule, ...]]:
    stem = Path(rel_path).with_suffix("").as_posix() if rel_path else ""
    normalized = _normalize_token_text(stem)

    if asset_class_for(Path(rel_path)) == "ui":
        return "excluded", ()
    for kw in config.protection.excluded_keywords:
        if _matches_keyword(normalized, kw):
            return "excluded", ()
    for spell in config.excluded_spells:
        if _matches_keyword(normalized, spell):
            return "excluded", ()

    matched: list[tuple[int, BrightmapRule]] = []
    for rule in config.rules:
        lengths = [
            len(_normalize_token_text(kw))
            for kw in rule.keywords
            if _matches_keyword(normalized, kw)
        ]
        if lengths:
            if rule.profile == "ui":
                return "matched", (rule,)
            matched.append((max(lengths), rule))

    if matched:
        # An active gene is the only mineral exception, even inside a glowing scene.
        for rule_id in ("dragon-gene-gem", "chrysm-shard", "chrysm-crystal"):
            for _, rule in matched:
                if rule.id == rule_id:
                    return "matched", (rule,)
        max_len = max(length for length, _ in matched)
        # Prefer compound matches (e.g. dragon_shrine over bare dragon).
        max_is_compound = any(
            "_" in _normalize_token_text(kw)
            for rule in (r for lng, r in matched if lng == max_len)
            for kw in rule.keywords
            if _matches_keyword(normalized, kw)
        )
        if max_is_compound:
            chosen = [rule for length, rule in matched if length == max_len]
        else:
            chosen = [rule for _, rule in matched]
        return "matched", tuple(chosen)

    auto_rules = tuple(rule for rule in config.rules if rule.auto_spectral)
    return "auto", auto_rules


def _hue_in_ranges(hue: float, ranges: tuple[tuple[float, float], ...]) -> bool:
    for lo, hi in ranges:
        if lo <= hue <= hi:
            return True
    return False


def material_for(path: Path, rgba, config: BrightmapConfig, asset_class=None):
    """Use the same material and emission policy for both companion generators."""
    role = asset_class_for(path)
    mode, rules = select_rules(path.as_posix(), config)
    rule = rules[0] if mode == "matched" else None
    if role == "ui" or asset_class == "ui" or (rule and rule.profile == "ui"):
        return "ui", "ui", None
    role = asset_class or role
    if rule and (rule.id == "dragon-gene-gem" or rule.profile == "hue_locked_crystal"):
        return role, "crystal", rule
    material = classify_material(path.as_posix(), rgba)
    if role in ("effects", "lights") and material != "crystal":
        material = "emissive"
    return role, material, None


@dataclass(frozen=True)
class BrightmapOptions:
    rules_index: Path = DEFAULT_RULES_INDEX
    suffix: str = "_e"
    hdr_gain: float = 1.0
    pack_out: Path | None = None
    pack_id: str = "brightmaps-generated"
    name: str = "Generated Brightmaps"
    version: str = "1.0.0"
    preview: bool = False
    preview_path: Path | None = None
    all_categories: bool = False
    report_path: Path | None = None
    pure_python: bool = False


@dataclass(frozen=True)
class _CanvasTarget:
    canvas: bytearray
    width: int
    ox: int
    oy: int
    panel_w: int
    panel_h: int


@dataclass(frozen=True)
class _PanelImage:
    width: int
    height: int
    pixels: bytes | bytearray
    channels: int
    additive: bytes | bytearray | None = None


def _is_ui_suppressed(
    total: int,
    rgba: bytes | bytearray,
    luma: list[float],
    prot: BrightmapProtection,
) -> bool:
    opaque = neutral_opaque = bright_neutral = 0
    for i in range(total):
        p = i * 4
        if rgba[p + 3] < prot.alpha_cutoff:
            continue
        opaque += 1
        _, sat, _ = rgb_to_hsv(
            rgba[p] / 255.0, rgba[p + 1] / 255.0, rgba[p + 2] / 255.0
        )
        if sat <= prot.ui_neutral_region_sat:
            neutral_opaque += 1
            if luma[i] >= prot.ui_flat_white_luma - 0.05:
                bright_neutral += 1
    return (
        opaque > 0
        and neutral_opaque / opaque >= prot.ui_neutral_coverage
        and bright_neutral / opaque >= prot.ui_bright_neutral_coverage
    )


def _eval_pixel_rules(
    rgb: tuple[float, float, float],
    alpha: int,
    lum: float,
    rule_gains: list[tuple[BrightmapRule, float]],
    used_ids: set[str],
) -> tuple[int, int, int]:
    r, g, b = rgb
    hue, sat, _ = rgb_to_hsv(r, g, b)
    best_r = best_g = best_b = 0
    for rule, eff_gain in rule_gains:
        if alpha < rule.min_alpha or lum < rule.min_luma or sat < rule.min_saturation:
            continue
        if rule.hue_ranges and not _hue_in_ranges(hue, rule.hue_ranges):
            continue
        lum_t = clamp01((lum - rule.min_luma) / max(1e-5, 1.0 - rule.min_luma))
        sat_t = clamp01(
            (sat - rule.min_saturation) / max(1e-5, 1.0 - rule.min_saturation)
        )
        soft = clamp01(rule.softness)
        intensity = (
            (soft + (1.0 - soft) * lum_t) * (soft + (1.0 - soft) * sat_t) * eff_gain
        )
        if intensity <= 0.0:
            continue
        if rule.profile == "hue_locked_crystal":
            intensity = min(intensity, 0.72)
        if rule.id == "dragon-gene-gem":
            # Limit all three channels together so HDR gain cannot shift the hue.
            intensity = min(intensity, 1 / srgb_to_linear(max(r, g, b)))
        cr = clamp_byte(srgb_to_linear(r) * intensity * 255.0)
        cg = clamp_byte(srgb_to_linear(g) * intensity * 255.0)
        cb = clamp_byte(srgb_to_linear(b) * intensity * 255.0)
        if cr or cg or cb:
            used_ids.add(rule.id)
            best_r = max(best_r, cr)
            best_g = max(best_g, cg)
            best_b = max(best_b, cb)
    return best_r, best_g, best_b


def generate_brightmap(
    width: int,
    height: int,
    rgba: bytes | bytearray,
    *,
    rel_path: str = "",
    config: BrightmapConfig | None = None,
    hdr_gain: float = 1.0,
) -> tuple[bytearray, str, tuple[str, ...], float, int]:
    """Generate a linear RGB brightmap buffer for decoded RGBA pixels."""
    cfg = config if config is not None else load_brightmap_config()
    prot = cfg.protection
    clamped_global = clamp_hdr_gain(hdr_gain, prot)

    mode, active_rules = select_rules(rel_path, cfg)
    total = width * height
    out_rgb = bytearray(total * 3)
    if mode == "excluded" or not active_rules:
        return out_rgb, mode, (), clamped_global, 0

    luma = luma_grid(width, height, rgba)
    if mode == "auto" and _is_ui_suppressed(total, rgba, luma, prot):
        return out_rgb, "ui_suppressed", (), clamped_global, 0

    rule_gains = [
        (
            rule,
            0.0
            if rule.gain <= 0.0
            else clamp_hdr_gain(rule.gain * clamped_global, prot),
        )
        for rule in active_rules
    ]
    used_ids: set[str] = set()
    peak_gain = max((eff for _, eff in rule_gains), default=clamped_global)
    lit_pixels = 0

    for i in range(total):
        p = i * 4
        alpha = rgba[p + 3]
        if alpha < prot.alpha_cutoff:
            continue
        rgb = (rgba[p] / 255.0, rgba[p + 1] / 255.0, rgba[p + 2] / 255.0)
        _, sat, _ = rgb_to_hsv(*rgb)
        lum = luma[i]
        if lum >= prot.ui_flat_white_luma and sat <= prot.ui_flat_white_max_sat:
            continue
        best_r, best_g, best_b = _eval_pixel_rules(
            rgb, alpha, lum, rule_gains, used_ids
        )
        if best_r or best_g or best_b:
            out = i * 3
            out_rgb[out : out + 3] = (best_r, best_g, best_b)
            lit_pixels += 1

    status = mode if lit_pixels > 0 else f"{mode}_unlit"
    ordered_ids = tuple(rule.id for rule, _ in rule_gains if rule.id in used_ids)
    return out_rgb, status, ordered_ids, peak_gain, lit_pixels


def _blit_scaled_panel(
    target: _CanvasTarget,
    image: _PanelImage,
    bg_rgb: tuple[int, int, int] = (18, 22, 30),
) -> None:
    for py in range(target.panel_h):
        sy = min(image.height - 1, (py * image.height) // target.panel_h)
        for px in range(target.panel_w):
            sx = min(image.width - 1, (px * image.width) // target.panel_w)
            si = sy * image.width + sx
            sp = si * image.channels
            if image.channels == 4:
                a = image.pixels[sp + 3] / 255.0
                r = image.pixels[sp] * a + bg_rgb[0] * (1.0 - a)
                g = image.pixels[sp + 1] * a + bg_rgb[1] * (1.0 - a)
                b = image.pixels[sp + 2] * a + bg_rgb[2] * (1.0 - a)
            else:
                r = float(image.pixels[sp])
                g = float(image.pixels[sp + 1])
                b = float(image.pixels[sp + 2])
            if image.additive is not None:
                ap = si * 3
                r += image.additive[ap]
                g += image.additive[ap + 1]
                b += image.additive[ap + 2]
            dp = ((target.oy + py) * target.width + (target.ox + px)) * 3
            target.canvas[dp] = clamp_byte(r)
            target.canvas[dp + 1] = clamp_byte(g)
            target.canvas[dp + 2] = clamp_byte(b)


def build_preview_sheet(
    rows: list[tuple[int, int, bytes | bytearray, bytes | bytearray]],
    *,
    min_tile: int = 64,
    max_tile: int = 160,
    pad: int = 6,
    divider: int = 2,
) -> tuple[int, int, bytearray]:
    """Render a side-by-side RGB contact sheet: source | brightmap | additive preview."""
    if not rows:
        return 1, 1, bytearray((18, 22, 30))

    panel_dims: list[tuple[int, int]] = []
    for w, h, _, _ in rows:
        longest = max(w, h, 1)
        if longest < min_tile:
            scale = min_tile / longest
        elif longest > max_tile:
            scale = max_tile / longest
        else:
            scale = 1.0
        panel_dims.append((max(1, round(w * scale)), max(1, round(h * scale))))

    col_w = max(pw for pw, _ in panel_dims)
    canvas_w = pad * 2 + col_w * 3 + (pad + divider) * 2
    canvas_h = pad + sum(ph + pad for _, ph in panel_dims)

    bg = (18, 22, 30)
    sep = (42, 50, 66)
    canvas = bytearray(canvas_w * canvas_h * 3)
    for i in range(0, len(canvas), 3):
        canvas[i : i + 3] = bytes(bg)

    y = pad
    col_stride = col_w + pad + divider
    div1_x = col_w + pad + (pad // 2) - 1
    div2_x = col_w * 2 + pad * 2 + divider + (pad // 2) - 1
    for (w, h, src_rgba, em_rgb), (pw, ph) in zip(rows, panel_dims, strict=True):
        dx = (col_w - pw) // 2
        _blit_scaled_panel(
            _CanvasTarget(canvas, canvas_w, pad + dx, y, pw, ph),
            _PanelImage(w, h, src_rgba, 4),
            bg,
        )
        _blit_scaled_panel(
            _CanvasTarget(canvas, canvas_w, pad + col_stride + dx, y, pw, ph),
            _PanelImage(w, h, em_rgb, 3),
            bg,
        )
        _blit_scaled_panel(
            _CanvasTarget(canvas, canvas_w, pad + col_stride * 2 + dx, y, pw, ph),
            _PanelImage(w, h, src_rgba, 4, additive=em_rgb),
            bg,
        )
        for ry in range(y, y + ph):
            for sep_x in (div1_x, div2_x):
                for sx in range(divider):
                    cx = sep_x + sx
                    if 0 <= cx < canvas_w:
                        dp = (ry * canvas_w + cx) * 3
                        canvas[dp : dp + 3] = bytes(sep)
        y += ph + pad
    return canvas_w, canvas_h, canvas


def _format_manifest_toml(
    options: BrightmapOptions,
    hdr_gain: float,
    results: list[BrightmapResult],
    unique_count: int,
) -> str:
    lines = format_pack_header_toml(
        options.pack_id,
        options.name,
        options.version,
        "brightmaps",
        (
            "brightmaps = true",
            f"suffix = {toml_str(options.suffix)}",
            f"hdr_gain = {hdr_gain:.2f}",
            f"source_files = {len(results)}",
            f"unique_maps = {unique_count}",
            "",
        ),
    )
    for item in results:
        rules_toml = ", ".join(toml_str(r) for r in item.matched_rules)
        lines.extend(
            [
                "[[maps]]",
                f"source = {toml_str(item.source)}",
                f"output = {toml_str(item.output)}",
                f"key = {toml_str(item.key)}",
                f"sha256 = {toml_str(item.sha256)}",
                f"width = {item.width}",
                f"height = {item.height}",
                f"status = {toml_str(item.status)}",
                f"effective_gain = {item.effective_gain:.2f}",
                f"lit_pixels = {item.lit_pixels}",
                f"total_pixels = {item.total_pixels}",
                f"rules = [{rules_toml}]",
                "",
            ]
        )
    return "\n".join(lines)


def _format_report_json(
    options: BrightmapOptions,
    hdr_gain: float,
    config: BrightmapConfig,
    results: list[BrightmapResult],
    unique_count: int,
) -> bytes:
    rule_to_category: dict[str, str] = {}
    for rule_file in config.rule_files:
        doc = tomllib.loads(rule_file.read_text(encoding="utf-8"))
        file_id = str(doc.get("id", rule_file.stem))
        for raw in doc.get("rules", ()):
            rule_to_category[str(raw["id"])] = file_id

    status_counts: dict[str, int] = {}
    category_counts: dict[str, int] = {}
    for item in results:
        status_counts[item.status] = status_counts.get(item.status, 0) + 1
        seen_cats = {
            rule_to_category[rid]
            for rid in item.matched_rules
            if rid in rule_to_category
        }
        for cat in seen_cats:
            category_counts[cat] = category_counts.get(cat, 0) + 1

    payload = {
        "schema": 1,
        "id": options.pack_id,
        "name": options.name,
        "version": options.version,
        "all_categories": options.all_categories,
        "rule_files_count": len(config.rule_files),
        "rules_count": len(config.rules),
        "suffix": options.suffix,
        "hdr_gain": round(hdr_gain, 4),
        "total_files": len(results),
        "unique_maps": unique_count,
        "status_counts": dict(sorted(status_counts.items())),
        "category_counts": dict(sorted(category_counts.items())),
        "assets": [
            {
                "source": item.source,
                "emissive": item.output,
                "normal": item.normal_output,
                "orm": item.orm_output,
                "material_class": item.material_class,
                "key": item.key,
                "sha256": item.sha256,
                "width": item.width,
                "height": item.height,
                "status": item.status,
                "rules": list(item.matched_rules),
                "effective_gain": round(item.effective_gain, 4),
                "lit_pixels": item.lit_pixels,
                "total_pixels": item.total_pixels,
            }
            for item in results
        ],
    }
    return (json.dumps(payload, indent=2, sort_keys=True) + "\n").encode()


def _write_brightmap_companions(
    output_dir: Path,
    rel_path: Path,
    key: str,
    width: int,
    height: int,
    rgba: bytes | bytearray,
    mat_class: str,
    pure_python: bool,
    unique_pbr_blobs: dict[str, bytes],
) -> tuple[str, str]:
    normal_rgb, orm_rgb, _ = generate_pbr_maps(
        width, height, rgba, material_class=mat_class
    )
    normal_blob = encode_png(
        width, height, normal_rgb, rgba=False, pure_python=pure_python
    )
    orm_blob = encode_png(width, height, orm_rgb, rgba=False, pure_python=pure_python)
    normal_rel = rel_path.with_name(f"{rel_path.stem}_n.png")
    orm_rel = rel_path.with_name(f"{rel_path.stem}_orm.png")
    (output_dir / normal_rel).write_bytes(normal_blob)
    (output_dir / orm_rel).write_bytes(orm_blob)
    normal_path, orm_path, _ = companion_paths(key)
    if (
        unique_pbr_blobs.setdefault(normal_path, normal_blob) != normal_blob
        or unique_pbr_blobs.setdefault(orm_path, orm_blob) != orm_blob
    ):
        raise ValueError(f"Conflicting materials for {key}")
    return normal_rel.as_posix(), orm_rel.as_posix()


def _process_brightmap_file(
    png_path: Path,
    input_dir: Path,
    output_dir: Path,
    config: BrightmapConfig,
    clamped_gain: float,
    options: BrightmapOptions,
    unique_blobs: dict[str, bytes],
    unique_pbr_blobs: dict[str, bytes],
    variants: dict[str, tuple[str | None, bytes]],
) -> tuple[BrightmapResult, tuple[int, int, bytearray, bytearray]]:
    rel_path = png_path.relative_to(input_dir)
    rel_posix = rel_path.as_posix()
    width, height, rgba = load_rgba(png_path, pure_python=options.pure_python)
    digest = rgba_sha256(width, height, rgba)
    bound = render_key(rel_path, width, height, albedo=False)
    em_rgb, status, matched_rules, effective_gain, lit_pixels = generate_brightmap(
        width,
        height,
        rgba,
        rel_path=rel_posix,
        config=config,
        hdr_gain=clamped_gain,
    )
    if bound:
        em_rgb = emission_mask(em_rgb)
    blob = encode_png(
        width, height, em_rgb, rgba=False, pure_python=options.pure_python
    )
    mat_class = (
        material_for(rel_path, rgba, config)[1] if options.all_categories else None
    )
    key = bound or digest[:16]
    variant = (mat_class, blob)
    if not bound and variants.setdefault(key, variant) != variant:
        key = hashlib.sha256(f"{digest}:{mat_class}".encode() + blob).hexdigest()[:16]
    out_rel = rel_path.with_name(f"{rel_path.stem}{options.suffix}.png")
    out_file = output_dir / out_rel
    out_file.parent.mkdir(parents=True, exist_ok=True)
    out_file.write_bytes(blob)
    if (
        unique_blobs.setdefault(f"media/emissive/{key}{options.suffix}.png", blob)
        != blob
    ):
        raise ValueError(f"Conflicting brightmaps for {key}")
    normal_out: str | None = None
    orm_out: str | None = None
    if mat_class is not None:
        normal_out, orm_out = _write_brightmap_companions(
            output_dir,
            rel_path,
            key,
            width,
            height,
            rgba,
            mat_class,
            options.pure_python,
            unique_pbr_blobs,
        )
    result = BrightmapResult(
        source=rel_posix,
        output=out_rel.as_posix(),
        key=key,
        sha256=digest,
        width=width,
        height=height,
        status=status,
        matched_rules=matched_rules,
        effective_gain=effective_gain,
        lit_pixels=lit_pixels,
        total_pixels=width * height,
        normal_output=normal_out,
        orm_output=orm_out,
        material_class=mat_class,
    )
    return result, (width, height, rgba, em_rgb)


def _write_brightmap_outputs(
    output_dir: Path,
    options: BrightmapOptions,
    clamped_gain: float,
    config: BrightmapConfig,
    results: list[BrightmapResult],
    unique_blobs: dict[str, bytes],
    unique_pbr_blobs: dict[str, bytes],
    preview_rows: list[tuple[int, int, bytes | bytearray, bytes | bytearray]],
) -> None:
    manifest_bytes = _format_manifest_toml(
        options, clamped_gain, results, len(unique_blobs)
    ).encode("utf-8")
    (output_dir / "brightmaps-manifest.toml").write_bytes(manifest_bytes)
    report_bytes: bytes | None = None
    if options.all_categories or options.report_path is not None:
        report_bytes = _format_report_json(
            options, clamped_gain, config, results, len(unique_blobs)
        )
        dest_report = options.report_path or (output_dir / "brightmaps-report.json")
        dest_report.parent.mkdir(parents=True, exist_ok=True)
        dest_report.write_bytes(report_bytes)
    if options.preview or options.preview_path is not None:
        sheet_w, sheet_h, sheet_rgb = build_preview_sheet(preview_rows)
        sheet_bytes = encode_png(
            sheet_w, sheet_h, sheet_rgb, rgba=False, pure_python=options.pure_python
        )
        dest_preview = options.preview_path or (output_dir / "brightmaps_preview.png")
        dest_preview.parent.mkdir(parents=True, exist_ok=True)
        dest_preview.write_bytes(sheet_bytes)
    if options.pack_out is None:
        return
    entries: dict[str, bytes] = dict(unique_blobs)
    entries.update(unique_pbr_blobs)
    entries["brightmaps.toml"] = config.index_path.read_bytes()
    entries["brightmaps-manifest.toml"] = manifest_bytes
    if report_bytes is not None:
        entries["brightmaps-report.json"] = report_bytes
    if config.mapping_path is not None:
        entries["mapping.toml"] = config.mapping_path.read_bytes()
    for rule_file in config.rule_files:
        entries[f"rules/{rule_file.name}"] = rule_file.read_bytes()
    entries["mod.toml"] = (
        "schema = 1\n"
        f"id = {toml_str(options.pack_id)}\n"
        f"name = {toml_str(options.name)}\n"
        f"version = {toml_str(options.version)}\n"
        'category = "brightmaps"\n'
        'description = "Generated companion brightmaps with schema 1 rules and UI protection."\n'
        "brightmaps = true\n"
    ).encode()
    options.pack_out.parent.mkdir(parents=True, exist_ok=True)
    write_pack(options.pack_out, entries)


def generate_directory(
    input_dir: Path,
    output_dir: Path,
    options: BrightmapOptions = BrightmapOptions(),
) -> list[BrightmapResult]:
    if options.suffix not in SUPPORTED_SUFFIXES:
        raise ValueError(
            f"Unsupported suffix {options.suffix!r}; use one of {SUPPORTED_SUFFIXES}"
        )
    png_files = albedo_sources(input_dir, output_dir)
    config = load_brightmap_config(options.rules_index)
    clamped_gain = clamp_hdr_gain(options.hdr_gain, config.protection)
    output_dir.mkdir(parents=True, exist_ok=True)
    results: list[BrightmapResult] = []
    preview_rows: list[tuple[int, int, bytes | bytearray, bytes | bytearray]] = []
    unique_blobs: dict[str, bytes] = {}
    unique_pbr_blobs: dict[str, bytes] = {}
    variants: dict[str, tuple[str | None, bytes]] = {}
    want_preview = options.preview or options.preview_path is not None
    for png_path in png_files:
        result, row = _process_brightmap_file(
            png_path,
            input_dir,
            output_dir,
            config,
            clamped_gain,
            options,
            unique_blobs,
            unique_pbr_blobs,
            variants,
        )
        results.append(result)
        if want_preview:
            preview_rows.append(row)
    _write_brightmap_outputs(
        output_dir,
        options,
        clamped_gain,
        config,
        results,
        unique_blobs,
        unique_pbr_blobs,
        preview_rows,
    )
    return results


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    add_pack_cli_args(
        parser,
        output_help="Output directory for companion brightmap PNGs",
        default_id="brightmaps-generated",
        default_name="Generated Brightmaps",
        pack_help="Optional output path for deterministic schema = 1 .zip archive",
    )
    parser.add_argument(
        "--rules",
        type=Path,
        default=DEFAULT_RULES_INDEX,
        help="Path to schema = 1 brightmaps.toml index",
    )
    parser.add_argument(
        "--suffix",
        choices=SUPPORTED_SUFFIXES,
        default="_e",
        help="Companion filename suffix (_e or _brightmap)",
    )
    parser.add_argument(
        "--gain",
        type=float,
        default=1.0,
        help="Global HDR emissive gain multiplier (clamped by rule bounds)",
    )
    parser.add_argument(
        "--preview",
        action="store_true",
        help="Write side-by-side contact sheet (source | brightmap | additive preview)",
    )
    parser.add_argument(
        "--preview-out",
        type=Path,
        help="Optional custom output path for the preview PNG",
    )
    parser.add_argument(
        "--all-categories",
        action="store_true",
        help="Generate companion _e/_n/_orm maps and deterministic brightmaps-report.json",
    )
    parser.add_argument(
        "--report",
        type=Path,
        help="Optional custom output path for the deterministic JSON summary report",
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    options = BrightmapOptions(
        rules_index=args.rules,
        suffix=args.suffix,
        hdr_gain=args.gain,
        pack_out=args.pack_out,
        pack_id=args.pack_id,
        name=args.name,
        version=args.version,
        preview=args.preview,
        preview_path=args.preview_out,
        all_categories=args.all_categories,
        report_path=args.report,
        pure_python=args.pure_python,
    )
    results = generate_directory(args.input_dir, args.output_dir, options)
    print(f"Generated {len(results)} brightmap companion files in {args.output_dir}")
    if args.all_categories or args.report is not None:
        dest_report = args.report or (args.output_dir / "brightmaps-report.json")
        print(f"Wrote JSON summary report {dest_report}")
    if args.preview or args.preview_out is not None:
        dest = args.preview_out or (args.output_dir / "brightmaps_preview.png")
        print(f"Wrote preview contact sheet {dest}")
    if args.pack_out is not None:
        print(f"Wrote deterministic pack {args.pack_out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
