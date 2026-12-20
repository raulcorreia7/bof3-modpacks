"""Build the file:// comparison browser from checked local outputs."""

import json
import shutil
import sys
from pathlib import Path


def load(path):
    return json.loads(path.read_text())


def gallery(root, release):
    t2 = root / "work/t2-prepared"
    catalog = load(root / "work/t1-extracted/disc_catalog.json")
    titles = {
        unit["archive"]: unit["title"]
        for group in catalog["groups"]
        for section in group["sections"]
        for unit in section["units"]
    }
    enemies = {}
    for file in sorted((t2 / "data/encounters").glob("*.json")):
        enemies[file.stem.split("_")[-1]] = sorted(
            {
                f"{e['name']} #{e['enemy_id']}"
                for e in load(file)["enemies"]
                if e["name"].strip()
            }
        )
    sheets = []
    for row in load(t2 / "prepared.json")["sprites"]:
        name = f"{row['bank']}-s{row['section']}"
        sheet = load(root / "frames" / name / "frames.json")
        frames = [
            [f["file"], *f["offset"], *f["size"], f["duration"], f["name"]]
            for f in sheet["frames"]
        ]
        sheets.append(
            [
                name,
                titles.get(row["source"], row["source"]),
                str(Path(row["frames_dir"]).relative_to(root)),
                frames,
            ]
        )
    maps = load(release / "map-packs.json")
    for row in maps:
        area = row["area"]
        row["original"] = str(
            next((t2 / "meshes").glob(f"*_{area}.glb")).relative_to(root)
        )
        row["enemies"] = enemies.get(area, [])
    if not (root / "maps").exists():
        shutil.copytree(release / "maps", root / "maps")
    masks = root / "brightmaps/index.json"
    data = {
        "masks": {r["key"]: r["png"] for r in load(masks)["masks"]}
        if masks.exists()
        else {},
        "materials": (root / "materials").is_dir(),
        "maps": maps,
        "scenes": load(root / "scenes/index.json"),
        "sheets": sheets,
        "packs": load(root / "editions/faithful/packs/catalog.json")["packs"],
    }
    (root / "gallery.js").write_text(
        "const data=" + json.dumps(data, separators=(",", ":")) + ";\n"
    )
    for file in (
        "index.html",
        "viewer.js",
        "demo.html",
        "editor.html",
        "editor.js",
        "editor.css",
    ):
        shutil.copyfile(Path(__file__).parent / "web" / file, root / file)


if __name__ == "__main__":
    gallery(Path(sys.argv[1]).resolve(), Path(sys.argv[2]))
