"""One display policy per comparison, shared by field, story and gameplay controls."""

from ..styles import EDITIONS

CONTROLS = ("plain", "original", "raw", "enhanced", "lit", "smooth", "modern")
LIGHTING = {
    "balanced": ("faithful", "low"),
    "radiant": ("faithful", "high"),
    "revamp-lit": ("revamp", "high"),
    "rework-lit": ("rework", "high"),
}
MODES = (*CONTROLS, *EDITIONS, *LIGHTING)


def edition_for(mode):
    if mode in CONTROLS:
        return None
    if mode in EDITIONS:
        return mode
    return LIGHTING[mode][0]


def settings(mode, *, present=True):
    """Match the displayed frame. Vanilla remains a true 320×240 source."""
    if mode not in MODES:
        raise ValueError(f"Unknown comparison {mode}")
    look = {
        "enhanced": "enhanced",
        "lit": "enhanced",
        "smooth": "smooth",
        "modern": "modern_hd",
    }.get(mode, "vanilla")
    args = [
        "--set",
        f"video.look_preset={look}",
        "--internal-res",
        "1" if mode == "original" else "4",
    ]
    if mode == "plain" or edition_for(mode):
        args.extend(
            ["--set", "video.texture_scale=4x", "--set", "video.texture_policy=all"]
        )
    if mode in LIGHTING or mode == "lit":
        level = "high" if mode == "lit" else LIGHTING[mode][1]
        args.extend(
            [
                "--set",
                f"video.radiance_cascades={level}",
                "--set",
                "video.light_intensity=55",
                "--set",
                "video.light_reach=65",
            ]
        )
    if present and mode != "original":
        args.extend(["--set", "video.aspect=display", "--shot-present", "1280x960"])
    return args
