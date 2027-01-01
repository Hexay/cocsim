"""What a building has beside its level and mode: where an Air Sweeper points, a Spell Tower's spell and the crafted
defense on a Crafting Station. The keys are those of docs/scenarios.md."""
from cocsim import content
from cocsim.replay.build import WAR
from cocsim.replay.layout import MODE, SUFFIXES, layout_index
from cocsim.replay.stations import crafted_of
from cocsim.tables.common import gids

SETTINGS = ("aim", "weapon", "crafted")
STATION = "Crafting Station"
TURN = 45               # degrees; the game turns an aimed building by this much
FIRST_CRAFTED = "Headhunter Tower"      # on a new station; the most used in recorded battles


def steps(name: str) -> list[int]:
    """What the levels of a crafted defense's modules must add up to for each of its own levels after the first."""
    row = content.table("seasonal_defense_archetypes")[name][0]
    return [int(s) for s in str(row["TotalModuleLevelThresholds"]).split(";")]


def crafted() -> list[dict]:
    """[{"name", "tops": the highest level of each of its modules, "steps"}], the latest season first. It gains a level at
    each of the steps, which count its modules' levels from 0."""
    archetypes, modules = content.table("seasonal_defense_archetypes"), content.table("seasonal_defense_modules")
    names = [r["Archetypes"] for rows in reversed(content.table("seasonal_defense").values()) for r in rows]
    return [{"name": n, "tops": [len(modules[m]) for m in archetypes[n][0]["Modules"].split(";")], "steps": steps(n)}
            for n in names]


def look(row: dict) -> str:
    """The name of what a building looks like: itself or its crafted defense, and that one's level."""
    if "crafted" not in row:
        return "%s-%d" % (row["name"], row["level"])
    name, levels = row["crafted"]["name"], row["crafted"]["modules"]
    return "%s-%d" % (name, 1 + sum(sum(levels) - len(levels) >= s for s in steps(name)))


def options(name: str) -> dict:
    """{"cone": degrees an aimed building covers, or None, "turn", "weapons": [{"name", "level" that brings it}], "crafted"}."""
    rows = content.table("buildings")[name]
    return {"cone": rows[0].get("TargetingConeAngle") or None, "turn": TURN,
            "weapons": [{"name": r["UnlockWeaponMode"], "level": i + 1} for i, r in enumerate(rows) if r.get("UnlockWeaponMode")],
            "crafted": crafted() if name == STATION else []}


def fresh(name: str) -> dict:
    """The settings of a new building."""
    has = options(name)
    first = next((c for c in has["crafted"] if c["name"] == FIRST_CRAFTED), None)
    return {**({"aim": 0} if has["cone"] else {}), **({"weapon": has["weapons"][0]["name"]} if has["weapons"] else {}),
            **({"crafted": {"name": first["name"], "modules": first["tops"]}} if first else {})}


def opened(base: dict) -> dict:
    """`base` with the settings its buildings and traps have in the game's own fields under their own keys."""
    suffix = SUFFIXES[layout_index({**(base.get("client") or {}), "matchType": base.get("match_type", WAR)})]

    def rows(table):
        for row in base.get(table) or []:
            client = row.get("client") or {}
            yield {**_stored(row["name"], client), **({"alt_mode": True} if client.get(MODE[table] + suffix) else {}), **row}
    return {**base, "buildings": list(rows("buildings")), "traps": list(rows("traps"))}


def _stored(name, client):
    if not client:
        return {}
    weapon = next((n for n, id in gids("weapons").items() if id == client.get("attack_mode_weapon")), None)
    made = crafted_of(client) if name == STATION else None
    return {**({"aim": client["aim_angle"]} if "aim_angle" in client else {}), **({"weapon": weapon} if weapon else {}),
            **({"crafted": made} if made else {})}


def check(row: dict):
    """Raises a ValueError that says what a building can't have."""
    if not any(k in row for k in SETTINGS):
        return
    name, has = row["name"], options(row["name"])
    if "aim" in row and (not has["cone"] or row["aim"] not in range(0, 360)):
        raise ValueError("%s can't point at %s degrees" % (name, row["aim"]))
    if "weapon" in row and row["weapon"] not in [w["name"] for w in has["weapons"] if w["level"] <= row["level"]]:
        raise ValueError("%s has no %s at level %d" % (name, row["weapon"], row["level"]))
    if "crafted" in row:
        tops = next((c["tops"] for c in has["crafted"] if c["name"] == row["crafted"]["name"]), None)
        levels = row["crafted"]["modules"]
        if tops is None or len(levels) != len(tops) or not all(lv in range(1, top + 1) for lv, top in zip(levels, tops)):
            raise ValueError("%s has no %s with modules of levels %s" % (name, row["crafted"]["name"], levels))
