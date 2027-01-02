"""Resolve local asset, audio and opening packs for an Enhanced session."""

import argparse
import hashlib
import json
import re
import tomllib
from dataclasses import dataclass
from pathlib import Path
from typing import Literal
from zipfile import ZIP_DEFLATED, ZIP_STORED, ZipFile, ZipInfo

from pack_writer import resolve_pack

from ..project import mix

FAITHFUL_ITEMS = mix.FAITHFUL_ITEMS
MOVIES = ("stock", "faithful", "detail", "anime")
AUDIO = ("stock", "xa", "banks", "xa+banks")
MANIFEST = "assets/entries.toml"
CATALOG = "assets/catalog.json"


@dataclass(frozen=True)
class AssetPack:
    path: Path
    kind: Literal["archive", "bank", "score"]
    banks: dict | None = None

    def accepts(self, row):
        name = row["file"]
        if self.kind == "archive":
            return name == f"assets/entries/{row['archive'].lower()}/{row['entry']}.bin"
        if self.kind == "bank":
            return re.fullmatch(r"assets/banks/[a-z0-9_]+\.vb", name)
        return re.fullmatch(r"assets/music/[a-z0-9_]+\.sep", name)


def options(parser):
    media = parser.add_argument_group("Session assets, audio and movies")
    media.add_argument(
        "--media-only",
        action="store_true",
        help="Use original graphics without texture profiles, scripts or add-ons",
    )
    media.add_argument(
        "--audio",
        choices=AUDIO,
        help="Source audio by default. Choose XA streams, instrument/sample banks or both.",
    )
    media.add_argument(
        "--xa",
        action="append",
        default=[],
        metavar="GROUP_OR_PACK",
        help="Repeat for magic, movie, scenes, voice or an exact XA pack stem",
    )
    media.add_argument(
        "--bank",
        action="append",
        default=[],
        metavar="FAMILY_OR_BANK",
        help="Repeat for a family (bgm, bmagic, etc.) or exact bank ID",
    )
    media.add_argument(
        "--score",
        type=Path,
        action="append",
        default=[],
        help="Optional edited sequence ZIP (or legacy PK4; repeat for disjoint archives)",
    )
    media.add_argument(
        "--asset-file",
        type=Path,
        action="append",
        default=[],
        metavar="FILE.zip",
        help="Mount a checked Studio field or archive edit. Repeat for distinct entries.",
    )
    media.add_argument("--movie", choices=MOVIES, default="stock")
    media.add_argument(
        "--opening-tier", choices=("auto", "720", "1080", "1440"), default="auto"
    )
    media.add_argument("--audio-character", choices=("off", "clear", "warm"))
    media.add_argument("--low-pass", choices=("on", "off"))


def validate(args):
    if args.control and (
        set(args.extra).intersection(
            {"--pack", "--asset-pack", "--mods-dir", "--mod", "--opening-tier"}
        )
        or args.media_only
        or args.audio not in (None, "stock")
        or args.xa
        or args.bank
        or args.score
        or args.asset_file
        or args.movie != "stock"
        or args.audio_character
        or args.low_pass
    ):
        raise ValueError(
            "Renderer controls bypass all media changes. Use --media-only for media with original graphics."
        )
    validate_selection(args)
    if mix.ITEMS in args.addon and FAITHFUL_ITEMS in args.addon:
        raise ValueError("Choose one item pack")
    if "--vanilla" in args.extra and (
        args.xa
        or args.bank
        or args.score
        or args.asset_file
        or args.audio not in (None, "stock")
        or args.movie != "stock"
    ):
        raise ValueError("Enhanced --vanilla disables all asset and media packs")
    if "--asset-pack" in args.extra and (
        args.asset_file
        or args.bank
        or args.score
        or args.audio in ("banks", "xa+banks")
    ):
        raise ValueError("Use --asset-file to combine checked edits in one asset pack")


def validate_selection(args):
    if args.movie == "stock" and args.opening_tier != "auto":
        raise ValueError("Choose a movie variant before an opening tier")
    if (
        args.audio in ("stock", "banks")
        and args.xa
        or args.audio in ("stock", "xa")
        and args.bank
        or args.audio == "stock"
        and args.score
    ):
        raise ValueError("Audio preset conflicts with the selected packs")


def portable(root, media):
    """Only installed identifiers can enter a portable recipe. No file arguments."""
    choices = {
        "audio": AUDIO[1:],
        "movie": MOVIES[1:],
        "tier": ("720", "1080", "1440"),
        "character": ("off", "clear", "warm"),
        "low_pass": ("on", "off"),
    }
    if not isinstance(media, dict) or media.keys() - choices.keys() - {"xa", "banks"}:
        raise ValueError("Unknown media fields")
    for key, allowed in choices.items():
        if media.get(key, "") not in ("", *allowed):
            raise ValueError(f"Unknown media setting: {key}")
    for key, pattern in (
        ("xa", r"(?:magic|movie|scenes|voice|xa-(?:magic|movie|scenes|voice)-[0-9]+)"),
        ("banks", r"[a-z0-9_]{1,80}"),
    ):
        values = media.get(key, [])
        if (
            not isinstance(values, list)
            or not all(isinstance(v, str) and re.fullmatch(pattern, v) for v in values)
            or len(values) != len(set(values))
        ):
            raise ValueError(f"Invalid {key} selection")
    args = argparse.Namespace(
        root=root,
        audio=media.get("audio") or "stock",
        movie=media.get("movie") or "stock",
        opening_tier=media.get("tier") or "auto",
        audio_character=media.get("character"),
        low_pass=media.get("low_pass"),
        xa=media.get("xa", []),
        bank=media.get("banks", []),
        score=(),
        asset_file=(),
    )
    validate_selection(args)
    return args


def index(folder):
    data = json.loads(mix._file(folder / "index.json").read_text())
    if not isinstance(data, dict) or data.get("version") != 1:
        raise ValueError(f"Unknown audio index version in {folder}")
    return data


def xa_packs(folder, wanted):
    wanted = set(wanted)
    matched = set()
    seen = set()
    for row in index(folder)["packs"]:
        group = row["group"]
        name = row["file"]
        if (
            group not in ("magic", "movie", "voice", "scenes")
            or not re.fullmatch(rf"xa-{group}-[0-9]+\.(?:zip|pk4)", name)
            or name in seen
        ):
            raise ValueError(f"Invalid XA pack name {name}")
        seen.add(name)
        matches = {group, Path(name).stem}.intersection(wanted)
        if wanted and not matches:
            continue
        matched.update(matches)
        path = mix._file(folder / name)
        if path.stat().st_size != row["bytes"] or mix.digest(path) != row["sha256"]:
            raise ValueError(f"XA pack checksum mismatch for {name}")
        yield path
    if not seen or wanted - matched:
        raise ValueError(f"Missing XA packs {sorted(wanted - matched)}")


def bank_packs(folder, wanted):
    wanted = set(wanted)
    data = index(folder)
    banks = {k: r for k, r in data["banks"].items() if r["changed"]}
    if not banks or len(banks) != data["changed_banks"]:
        raise ValueError("Inconsistent bank catalog")
    if not wanted:
        yield AssetPack(mix._file(resolve_pack(folder, "banks")), "bank", banks)
        return
    matched = set()
    for name, row in banks.items():
        matches = {name, name.split("_", 1)[0]}.intersection(wanted)
        if not matches:
            continue
        if not re.fullmatch(r"[a-z0-9_]+", name) or row.get("pack") not in (
            f"by-bank/{name}.zip",
            f"by-bank/{name}.pk4",
        ):
            raise ValueError(f"Missing individual pack for {name}")
        matched.update(matches)
        yield AssetPack(mix._file(folder / row["pack"]), "bank", {name: row})
    if wanted - matched:
        raise ValueError(f"Unknown bank selection {sorted(wanted - matched)}")


def _targets(src, pack):
    names = src.namelist()
    metadata = {MANIFEST, CATALOG} if CATALOG in names else {MANIFEST}
    if (
        MANIFEST not in names
        or len(names) > 2048 + len(metadata)
        or len(names) != len(set(names))
        or any(
            not 0 < x.file_size <= 512 * 1024
            or x.flag_bits & 1
            or x.compress_type not in (ZIP_DEFLATED, ZIP_STORED)
            for x in src.infolist()
        )
        or sum(x.file_size for x in src.infolist() if x.filename not in metadata)
        > 128 * 1024**2
    ):
        raise ValueError(f"Invalid asset pack {pack.path}")
    data = tomllib.loads(src.read(MANIFEST).decode())
    rows = data.get("entries")
    if (
        set(data) != {"entries"}
        or not isinstance(rows, list)
        or not rows
        or len(rows) + len(metadata) != len(names)
        or (pack.banks and len(rows) != len(pack.banks))
    ):
        raise ValueError(f"Unexpected assets in {pack.path}")
    if CATALOG not in metadata:
        return zip(rows, [None] * len(rows), strict=True)
    catalog = json.loads(src.read(CATALOG))
    if (
        not isinstance(catalog, dict)
        or catalog.get("version") != 1
        or catalog.get("disc") != "SLUS_004.22"
        or not isinstance(catalog.get("entries"), list)
        or not all(isinstance(item, dict) for item in catalog["entries"])
    ):
        raise ValueError(f"Invalid asset catalog in {pack.path}")
    return zip(rows, catalog["entries"], strict=True)


def _check_record(row, payload, record):
    if (
        record.get("archive") != row["archive"].lower()
        or record.get("entry") != row["entry"]
        or record.get("file") != row["file"]
        or record.get("sha256") != row["sha256"]
        or record.get("type") not in (0, 3, 7, 10)
        or type(record.get("address")) is not int
        or not 0 <= record["address"] <= 0xFFFFFFFF
        or record.get("size") != len(payload)
        or record.get("replacement_size") != len(payload)
        or record.get("replacement_sha256") != hashlib.sha256(payload).hexdigest()
    ):
        raise ValueError(f"Asset catalog mismatch for {row['file']}")


def read_assets(pack):
    """Validate the payloads before merging the engine's single asset slot."""
    with ZipFile(pack.path) as src:
        seen = set()
        targets = set()
        for row, record in _targets(src, pack):
            if (
                not isinstance(row, dict)
                or set(row) != {"archive", "entry", "sha256", "file"}
                or not all(
                    isinstance(row[k], str) for k in ("file", "archive", "sha256")
                )
                or not re.fullmatch(r"BIN/[A-Z0-9_]+/[A-Z0-9_]+\.EMI", row["archive"])
                or not re.fullmatch(r"[0-9a-f]{64}", row["sha256"])
                or type(row["entry"]) is not int
                or not 0 <= row["entry"] < 127
            ):
                raise ValueError(f"Invalid asset target in {pack.path}")
            name = row["file"]
            target = (row["archive"], row["entry"])
            if name in seen or target in targets or not pack.accepts(row):
                raise ValueError(f"Unexpected payload {name}")
            seen.add(name)
            targets.add(target)
            payload = src.read(name)
            if record is not None:
                _check_record(row, payload, record)
            if pack.banks:
                expected = pack.banks[Path(name).stem]
                if (
                    row["archive"],
                    row["entry"],
                    row["sha256"],
                    len(payload),
                    hashlib.sha256(payload).hexdigest(),
                ) != (
                    expected["archive"],
                    expected["entry"],
                    expected["source_sha256"],
                    expected["bytes"],
                    expected["output_sha256"],
                ):
                    raise ValueError(f"Bank mismatch {name}")
            yield row, payload, record


def assets(inputs, temp):
    if not inputs:
        return None
    if len(inputs) == 1:
        for _ in read_assets(inputs[0]):
            pass
        return inputs[0].path
    path = temp / "selected-assets.zip"
    seen = set()
    files = set()
    manifest = []
    records = []
    size = 0
    with ZipFile(path, "x", compression=ZIP_STORED) as target:
        for source in inputs:
            for row, payload, record in read_assets(source):
                key = row["archive"], row["entry"]
                size += len(payload)
                if key in seen or row["file"] in files:
                    raise ValueError(f"Conflicting asset replacements for {key}")
                seen.add(key)
                files.add(row["file"])
                if len(seen) > 2048 or size > 128 * 1024**2:
                    raise ValueError("Enhanced asset limits exceeded")
                target.writestr(ZipInfo(row["file"]), payload)
                if record is not None:
                    records.append(record)
                manifest.append(
                    "[[entries]]\n"
                    + "".join(
                        f"{key} = {json.dumps(value)}\n" for key, value in row.items()
                    )
                )
        text = "\n".join(manifest)
        if len(text.encode()) > 512 * 1024:
            raise ValueError("Enhanced asset manifest exceeds 512 KiB")
        target.writestr(ZipInfo(MANIFEST), text)
        if len(records) == len(manifest):
            catalog = {"version": 1, "disc": "SLUS_004.22", "entries": records}
            data = json.dumps(catalog, separators=(",", ":")).encode()
            if len(data) <= 512 * 1024:
                target.writestr(ZipInfo(CATALOG), data)
    return path


def arguments(args, temp):
    packs = args.root / "audio/packs"
    flags = []
    if args.xa or args.audio in ("xa", "xa+banks"):
        for path in xa_packs(packs / "xa", args.xa):
            flags.extend(["--pack", path])
    selected = []
    if args.bank or args.audio in ("banks", "xa+banks"):
        selected.extend(bank_packs(packs / "banks", args.bank))
    selected.extend(AssetPack(path, "score") for path in args.score)
    selected.extend(AssetPack(path, "archive") for path in args.asset_file)
    if path := assets(selected, temp):
        flags.extend(["--asset-pack", path])
    if args.movie != "stock":
        path = resolve_pack(args.root / "movies", args.movie)
        with ZipFile(mix._file(path)) as movie:
            names = movie.namelist()
            allowed = {f"media/movies/opening{k}.mpg" for k in ("", "-720", "-1440")}
            if (
                not allowed.issubset(names)
                or set(names) - allowed - {"mod.toml"}
                or len(names) != len(set(names))
            ):
                raise ValueError(f"Unexpected files in {path.name}")
            for suffix in ("", "-720", "-1440"):
                if not movie.getinfo(f"media/movies/opening{suffix}.mpg").file_size:
                    raise ValueError(f"Empty opening movie tier in {path.name}")
        flags.extend(
            [
                "--pack",
                path,
                "--opening-tier",
                args.opening_tier,
                "--set",
                "qol.skip_logo=false",
            ]
        )
    if args.audio_character:
        flags.extend(["--set", f"audio.character={args.audio_character}"])
    if args.low_pass:
        flags.extend(
            ["--set", f"audio.low_pass={'true' if args.low_pass == 'on' else 'false'}"]
        )
    return flags


def faithful_items(path):
    if path.stem != FAITHFUL_ITEMS:
        raise ValueError("Expected faithful item archive")
    mix.items_archive(path)
