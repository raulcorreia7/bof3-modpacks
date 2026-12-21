"""Reproduce the alternate USA field views on isolated Enhanced camp cards."""

import hashlib
import shutil
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from faithful import capture_info
from pack_writer import write_pack

from ..project import base
from . import routes

# Each block starts from camp. A repeated warp keeps the same room loaded,
# so switching the order can change the first palette observed for a draw.
# fmt: off
VIEWS = (
    {
        4: ((66, 54),),
        28: ((41, 91), (66, 42), (54, 6), (18, 90), (6, 90)),
        36: ((75, 6), (68, 6), (69, 39), (75, 39), (75, 33), (69, 33), (68, 6)),
    },
    {
        39: ((92, 68), (18, 42), (18, 30), (91, 18), (7, 42), (7, 30), (91, 42), (67, 6), (41, 69)),
        46: ((24, 40), (55, 18), (55, 27)),
    },
    {
        74: ((37, 28), (35, 17), (35, 35), (17, 17), (17, 35), (17, 9), (35, 8)),
        77: ((120, 10), (114, 18), (99, 53), (54, 30), (29, 52), (93, 53)),
        79: ((7, 18), (15, 7), (91, 6), (198, 18), (190, 15)),
    },
    {
        84: ((18, 73), (30, 18), (42, 18), (57, 91)),
        98: ((6, 17), (6, 8)),
        99: ((36, 90), (13, 118), (9, 116), (18, 116), (8, 8), (26, 125), (44, 8), (36, 97), (43, 98)),
    },
    {
        100: ((71, 54), (72, 8), (8, 18), (77, 27)),
        101: ((42, 30), (30, 18), (42, 18)),
        117: ((7, 74), (89, 42), (30, 19), (40, 30), (81, 43)),
    },
    {
        131: ((45, 45), (66, 92)),
        134: ((84, 34), (42, 42)),
        136: ((10, 90), (18, 7), (6, 6), (18, 64), (29, 6), (53, 67), (8, 31)),
        141: ((66, 54), (91, 53)),
    },
    {
        144: ((23, 64), (71, 36), (36, 27), (63, 7)),
        148: ((25, 39), (42, 30)),
        153: ((20, 23),),
        154: ((23, 26),),
        156: ((71, 7),),
    },
    {
        167: ((30, 18), (14, 93), (42, 54), (30, 101), (30, 90), (42, 100)),
        168: ((20, 7), (101, 30)),
        169: ((6, 30), (18, 8), (9, 8), (9, 55), (29, 33)),
    },
    {
        175: ((27, 32), (54, 18)),
        176: ((51, 13),),
        177: ((45, 14), (54, 18)),
        178: ((44, 14), (30, 30), (54, 18)),
        179: ((50, 13),),
    },
    {
        180: ((7, 76), (18, 78), (45, 14)),
        181: ((45, 14),),
        182: ((45, 14), (51, 13)),
        183: ((65, 77), (44, 14), (6, 77), (44, 92), (74, 77), (21, 8), (20, 70)),
        184: ((68, 69), (44, 14), (42, 14)),
        185: ((44, 14), (42, 14)),
    },
    {
        187: ((33, 94),),
        188: ((18, 64),),
        192: ((20, 23),),
        197: ((7, 117), (42, 18), (6, 18), (42, 7)),
        198: ((23, 18),),
    },
)
# The wider sweep also sees 154 nearby draws. Rows are zero-based in the
# sorted new render keys. Verify the entire list before using these indices
# and verify the resulting edition separately so a shifted row fails closed.
SURVEY_DIGEST = "b473938dd39587b1ffb5474d31bc7027006f6f162a82c106a36e4580db398314"
LANDMARK_DIGEST = "c8ffd1ab77bbdcb7e29a9f6e660fa4595193ec0be819b7ef97f07db46ddf4fd6"
EXTRA_ROWS = {
    13, 22, 25, 28, 30, 35, 59, 75, 139, 147, 168, 203, 214, 218, 233, 238,
    239, 246, 247, 249, 253, 255, 258, 261, 266, 269, 279, 287, 291, 336,
    371, 383, 391, 394, 403, 405, 406, 411, 420, 430, 435, 436, 438, 446,
    450, 452, 453, 465, 474, 477, 479, 488, 497, 500, 510, 515, 525, 532,
    541, 557, 563, 565, 570, 574, 587, 593, 599, 602, 612, 616, 619, 620,
    622, 627, 632, 640, 666, 671, 676, 679, 690, 692, 700, 710, 711, 723,
    727, 731, 734, 739, 741, 743, 748, 749, 751, 753, 762, 779, 790, 791,
    793, 794, 798, 800, 801, 803, 806, 817, 819, 820, 821, 841, 843, 853,
    858, 866, 870, 878, 881, 883, 886, 887, 888, 890, 897, 902, 918, 938,
    940, 959, 974, 979, 984, 998, 1006, 1018, 1019, 1030, 1078, 1079,
    1081, 1086, 1087, 1088, 1092, 1093, 1095, 1097, 1099, 1104, 1108,
    1109, 1113, 1117,
}
# fmt: on


def scene_views(folder):
    # Area 005 locks the camera during its intro. The normal 420-frame
    # interval would restart the scene before any of these views appear.
    cells = ((17, 18), (90, 42), (7, 18), (102, 7), (110, 6), (113, 7), (18, 7), (7, 7))
    script = "\n".join(
        f"after({3900 + 180 * i}, function() game.field.warp(5,{x},{y},0) end)"
        for i, (x, y) in enumerate(cells)
    )
    mod = folder / "landmarks.pk4"
    write_pack(
        mod,
        {
            "mod.toml": b"""api_version = 1
api = 1
id = "landmarks"
name = "Field scene cameras"
capabilities = ["party.write"]
""",
            "scripts/control.luau": script.encode(),
        },
    )
    return mod


def check_keys(keys, expected, label):
    digest = hashlib.sha256("\n".join(keys).encode()).hexdigest()
    if digest != expected:
        raise ValueError(
            f"Unexpected USA {label} ({len(keys)} draws, {digest}). "
            "Check the unextended base, route, camp card and disc."
        )


def capture(binary, disc, seed, dest, existing, *, extra_directory=None):
    """Return original landmark pairs and optionally export neighboring draws."""
    for folder in (dest, extra_directory):
        if folder is not None and (folder.exists() or folder.is_symlink()):
            raise FileExistsError(folder)
    script = routes.ensure_route("fields").read_text()
    seen = set(existing)
    with tempfile.TemporaryDirectory(dir=dest.parent) as temp:
        stage = Path(temp).resolve()

        def run(job):
            index, views = job
            work = stage / str(index)
            work.mkdir()
            steps = [[area, x, y] for area, cells in views.items() for x, y in cells]
            scene = 5 in views
            return base.replay(
                binary,
                disc,
                work,
                script,
                7100 if scene else 2340 + 420 * len(steps),
                {"fast-cd-load"},
                camp=seed,
                field={"steps": steps, "loaded": sorted(views)},
                mods=(scene_views(work),) if scene else (),
            )

        jobs = (*VIEWS, {5: ((82, 7),)})
        with ThreadPoolExecutor(3) as pool:
            for dumps in pool.map(run, enumerate(jobs)):
                base.retain(dumps, "draws", stage, seen)

        keys = sorted(seen - existing)
        check_keys(keys, SURVEY_DIGEST, "field survey")
        selected = [key for i, key in enumerate(keys) if i not in EXTRA_ROWS]
        check_keys(selected, LANDMARK_DIGEST, "landmarks")
        draws = stage / "draws"
        for key in keys:
            capture_info(draws / f"{key}.bin")

        neighbors = stage / "neighbors"
        neighbors.mkdir()
        for i in EXTRA_ROWS:
            for suffix in (".bin", ".json"):
                path = draws / (keys[i] + suffix)
                path.rename(neighbors / path.name)
        if extra_directory is not None:
            shutil.copytree(neighbors, extra_directory)
        draws.rename(dest)
    return dest
