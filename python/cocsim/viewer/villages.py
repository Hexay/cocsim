"""The villages and recorded battles the viewer offers: python -m cocsim.viewer.villages VILLAGES [REPLAYS]

VILLAGES holds thNN/NAME/base.json files ({"buildings", "traps", "heroes"}), REPLAYS replay documents. Both are other
people's, so they are kept in ~/.cocsim and never in the repository."""
import argparse
import json
import re
from collections import Counter
from pathlib import Path

from cocsim import content
from cocsim.replay.split import army_of, base_of
from cocsim.rl.bases import convert

GUARDIAN = "m_currentGuardians_0"


def folder() -> Path:
    return content.home() / "villages"


def _guardians() -> dict[str, int]:
    """{character: the id of the guardian it is}. guardians.csv has no ids: they count its rows."""
    return {rows[0]["CharacterDatas"]: 107_000_000 + i for i, rows in enumerate(content.table("guardians").values())}


def village(source: dict, town_hall: int) -> dict:
    """A scenario base from an imported village, whose guardian is listed among its heroes."""
    ids = _guardians() if content.has_table("guardians") else {}
    guards = [h for h in source.get("heroes") or [] if h["hero"] in ids]
    base = convert({**source, "heroes": [h for h in source.get("heroes") or [] if h["hero"] not in ids]}, town_hall)
    if guards:
        guard, id = guards[0], ids[guards[0]["hero"]]
        own = {"m_pGuardian": id, "m_pGuardianUpgradeLevel": guard["level"] - 1}
        base["client"] = {"guardian_manager": {"m_pGuardians": [own]}}
        hall = next(b for b in base["buildings"] if b["name"] == "Town Hall")
        hall["client"] = {**hall.get("client", {}), GUARDIAN: id}
    return base


def collect_villages(source: Path) -> dict[int, list[dict]]:
    out: dict[int, list[dict]] = {}
    for file in sorted(source.rglob("base.json")):
        level = re.fullmatch(r"th(\d+)", file.parent.parent.name)
        if level:
            town_hall = int(level[1])
            name = file.parent.name.split("@")[0].split("__")[-1]
            out.setdefault(town_hall, []).append({"name": name, "base": village(json.loads(file.read_text()), town_hall)})
    return out


def collect_replays(source: Path) -> list[dict]:
    """[{"name", "attacker", "defender", "army", "doc"}]: both Town Halls, and the battle without the players' names. Copies
    of a battle count once."""
    out, seen, names = [], set(), Counter()
    for file in sorted(source.rglob("*.json")):
        doc = json.loads(file.read_text())
        if "level" not in doc or not doc.get("cmd"):
            continue
        for side in ("attacker", "defender"):
            doc[side] = {k: v for k, v in doc[side].items() if k not in ("name", "alliance_name", "tag")}
        battle = json.dumps(doc, sort_keys=True)
        if battle in seen:
            continue
        seen.add(battle)
        name = file.name.split(".")[0]
        names[name] += 1
        army = army_of(doc)
        if names[name] > 1:
            name = "%s-%d" % (name, names[name])
        out.append({"name": name, "attacker": army["town_hall"], "defender": base_of(doc)["town_hall"],
                    "army": army, "doc": doc})
    return out


def load_villages(town_hall: int) -> list[dict]:
    return json.loads((folder() / ("th%d.json" % town_hall)).read_text())


def load_index() -> dict:
    """{"villages": {town hall: [name]}, "replays": [{"name", "attacker", "defender", "army"}]}, empty before an import."""
    file = folder() / "index.json"
    return json.loads(file.read_text()) if file.is_file() else {"villages": {}, "replays": []}


def load_replay(name: str) -> dict:
    return json.loads((folder() / "replays" / (Path(name).name + ".json")).read_text())


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("villages", type=Path)
    ap.add_argument("replays", type=Path, nargs="?")
    a = ap.parse_args()
    with content.using(content.DEFAULT):
        villages = collect_villages(a.villages)
        replays = collect_replays(a.replays) if a.replays else []
    (folder() / "replays").mkdir(parents=True, exist_ok=True)
    for town_hall, rows in villages.items():
        (folder() / ("th%d.json" % town_hall)).write_text(json.dumps(rows))
    for r in replays:
        (folder() / "replays" / (r["name"] + ".json")).write_text(json.dumps(r.pop("doc")))
    index = {"villages": {t: [v["name"] for v in rows] for t, rows in sorted(villages.items())}, "replays": replays}
    (folder() / "index.json").write_text(json.dumps(index))
    print("%s: %d villages of %d Town Halls, %d recorded battles"
          % (folder(), sum(map(len, villages.values())), len(villages), len(replays)))


if __name__ == "__main__":
    main()
