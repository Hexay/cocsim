"""The troops that defend a village from its Clan Castle."""
from cocsim import content
from cocsim.viewer.roster import roster

CASTLE = "Clan Castle"
DONORS = 2              # Town Halls above the village's that its troops come from, as in recorded battles
HIGHEST = 19


def offered(town_hall: int) -> dict:
    """{"units": [{"name", "level", "space"}], "space": [troop housing per level of the Clan Castle]}."""
    units = roster(min(town_hall + DONORS, HIGHEST))["units"]
    return {"units": [{k: u[k] for k in ("name", "level", "space")} for u in units if u["group"] != "squad"], "space": _space()}


def _space() -> list[int]:
    return [r.get("HousingSpace") or 0 for r in content.table("buildings")[CASTLE]]


def check(base: dict):
    """Raises a ValueError that says why the troops can't be in the village's Clan Castle."""
    rows = base.get("clan_castle") or []
    if not rows:
        return
    table, taken = content.table("characters"), 0
    castle = next((b for b in base["buildings"] if b["name"] == CASTLE), None)
    if not castle:
        raise ValueError("defending troops need a Clan Castle")
    for row in rows:
        if row.get("unit") not in table:
            raise ValueError("no %s can defend from the Clan Castle" % (row.get("unit") or row.get("spell")))
        if not 1 <= row["level"] <= len(table[row["unit"]]) or row["count"] < 0:
            raise ValueError("%s has no level %s" % (row["unit"], row["level"]))
        taken += (table[row["unit"]][0].get("HousingSpace") or 1) * row["count"]
    room = _space()[castle["level"] - 1]
    if taken > room:
        raise ValueError("the Clan Castle has room for %d, not %d" % (room, taken))
