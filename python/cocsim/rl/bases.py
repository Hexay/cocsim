"""The bases the agent attacks: `~/.cocsim/bases/th<N>.json`, {"train": [...], "test": [...]} of {"name", "base"}.

They are layouts other people made, so they are not part of the repository. `python -m cocsim.rl.bases FOLDER` imports
them from a folder with `panels/*.json` (base lists, near-duplicates kept on one side of the split) and `bases/`."""
import argparse
import json
from pathlib import Path

from cocsim import content
from cocsim.geometry import MAP, footprint

TOWN_HALL = 9
WAR = 5
TRAIN, TEST = ("train",), ("test", "test_extra")
SYMMETRIES = 8


def path(town_hall=TOWN_HALL) -> Path:
    return content.home() / "bases" / ("th%d.json" % town_hall)


def load(split, town_hall=TOWN_HALL):
    """[{"name", "base"}] of "train" or "test"."""
    file = path(town_hall)
    if not file.is_file():
        raise FileNotFoundError("no bases at %s; run: python -m cocsim.rl.bases FOLDER" % file)
    return json.loads(file.read_text())[split]


def symmetric(base, k):
    """`base` under map symmetry `k`: a mirror for k >= 4, then k % 4 quarter turns."""
    def move(row, w, h):
        x, y, aim = row["x"], row["y"], row.get("aim", 0)
        if k >= 4:
            x = MAP - x - w
            aim = 180 - aim
        for _ in range(k % 4):
            x, y, w, h = MAP - y - h, x, h, w
            aim += 90
        return {**row, "x": x, "y": y, **({"aim": aim % 360} if "aim" in row else {})}
    out = dict(base)
    for table, key in (("buildings", "name"), ("traps", "name"), ("heroes", "hero")):
        out[table] = [move(r, *footprint("hero_flags" if table == "heroes" else table, r[key])) for r in base.get(table) or []]
    return out


def _row(row):
    out = {k: row[k] for k in ("name", "level", "x", "y") if k in row}
    if row.get("alt_mode"):
        out["alt_mode"] = True
    if "facing_deg" in row:     # counted from -x, the game's from +x
        out["aim"] = (row["facing_deg"] + 180) % 360
    if row.get("weapon"):
        out["weapon"] = row["weapon"]
    if row.get("crafted"):      # the source doesn't say its modules' levels
        out["crafted"] = {"name": row["crafted"], "modules": [1, 1, 1]}
    if row.get("air_mode"):
        out["client"] = {"air_mode": True}
    return out


def convert(source, town_hall):
    """A scenario base from an imported one."""
    return {"town_hall": town_hall, "match_type": WAR, "buildings": [_row(r) for r in source["buildings"]],
            "traps": [_row(r) for r in source.get("traps") or []],
            "heroes": [{k: h[k] for k in ("hero", "level", "x", "y")} for h in source.get("heroes") or []]}


def collect(folder, town_hall=TOWN_HALL):
    def rows(panels):
        for panel in panels:
            for entry in json.loads((folder / "panels" / (panel + ".json")).read_text())["bases"]:
                if entry["town_hall"] == town_hall:
                    where = folder.parent / entry["dir"] / "base.json"
                    yield {"name": where.parent.name, "base": convert(json.loads(where.read_text()), town_hall)}
    return {"train": list(rows(TRAIN)), "test": list(rows(TEST))}


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("folder", type=Path)
    ap.add_argument("--town-hall", type=int, default=TOWN_HALL)
    a = ap.parse_args()
    out, file = collect(a.folder, a.town_hall), path(a.town_hall)
    file.parent.mkdir(parents=True, exist_ok=True)
    file.write_text(json.dumps(out))
    print("%s: %d train, %d test" % (file, len(out["train"]), len(out["test"])))


if __name__ == "__main__":
    main()
