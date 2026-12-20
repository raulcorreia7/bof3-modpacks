"""Edition identifiers and optional channel curves for world art."""

EDITIONS = ("faithful", "revamp", "amber", "jade", "dusk")
# Per-channel maximum lift in midtones. Keep black and white points fixed.
TINTS = {"amber": (13, 4, -10), "jade": (-10, 9, 3), "dusk": (4, -7, 16)}


def edition_root(root, edition):
    return root / "editions" / edition


def grade(image, edition):
    if edition not in TINTS:
        return image
    table = [
        round(x + lift * 4 * x * (255 - x) / 255**2)
        for lift in TINTS[edition]
        for x in range(256)
    ]
    return image.point(table)
