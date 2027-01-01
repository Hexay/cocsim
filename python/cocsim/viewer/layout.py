"""What the client needs to draw a village: rows with sizes, ranges and classes from the game's tables."""
import numpy as np

from cocsim import content
from cocsim.geometry import deployable, footprint
from cocsim.replay.build import IDS
from cocsim.viewer.settings import look, opened

CLASSES = ("Defense", "Resource", "Army")
UNITS = ("characters", "heroes", "pets")


def described(table: str, name: str, level: int, other: bool = False) -> dict:
    """{"data", "name", "w", "h", "class", "range" in tiles, "air": shoots at air, "modes": has another mode}."""
    rows = content.table(table)[name]
    w, h = footprint("hero_flags" if table == "heroes" else table, name)
    reach, air = _reach(rows[level - 1], other) if table == "buildings" else (0, False)
    return {"data": content.ids(table)[name], "name": name, "w": w, "h": h, "range": reach, "air": air,
            "class": _class(name, rows[0]) if table == "buildings" else "Trap" if table == "traps" else "Hero",
            "modes": bool(rows[0].get("AltAttackMode") or rows[0].get("HasAltMode"))}


def layout(base: dict) -> dict:
    """{"townHall", "buildings", "traps", "flying", "bursts", "closed": tiles where no troop can be put, as
    x * MAP + y}. Rows without an "id" are numbered as build.py does."""
    base = opened(base)
    buildings = [{"id": b.get("id", IDS["buildings"] + i), "level": b["level"], "x": b["x"], "y": b["y"], "look": look(b),
                  "other": bool(b.get("alt_mode")), **described("buildings", b["name"], b["level"], bool(b.get("alt_mode")))}
                 for i, b in enumerate(base["buildings"])]
    traps = [{"id": t.get("id", IDS["traps"] + i), "name": t["name"], "level": t["level"], "x": t["x"], "y": t["y"],
              "w": footprint("traps", t["name"])[0], "other": bool(t.get("alt_mode"))} for i, t in enumerate(base["traps"])]
    hall = next(b["level"] for b in base["buildings"] if b["name"] == "Town Hall")
    return {"townHall": hall, "buildings": buildings, "traps": traps, "flying": flying(), "bursts": bursts(),
            "closed": np.flatnonzero(~deployable(base)).tolist()}


def flying() -> list[int]:
    """The ids of everything that flies."""
    return [content.ids(t)[name] for t in UNITS for name, rows in content.table(t).items() if rows[0].get("IsFlying")]


def bursts() -> dict[int, float]:
    """How far, in tiles, everything that explodes when it dies does."""
    return {content.ids(t)[name]: rows[0]["DieDamageRadius"] / 100 for t in UNITS for name, rows in content.table(t).items()
            if rows[0].get("DieDamageRadius") and any(r.get("DieDamage") for r in rows)}


def _reach(row, other):
    pre = "Alt" if other and (row.get("AltAttackRange") or row.get("AltDPS")) else ""
    return (row.get(pre + "AttackRange") or 0) / 100, bool(row.get(pre + "AirTargets"))


def _class(name, row):
    if name in ("Wall", "Town Hall"):
        return name
    return row["BuildingClass"] if row.get("BuildingClass") in CLASSES else "Other"
