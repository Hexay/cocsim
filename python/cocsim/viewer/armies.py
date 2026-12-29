"""What an attacker of each Town Hall can bring, from the game's tables, and what a battle's army comes down to."""
from typing import NamedTuple

from cocsim import content
from cocsim.replay.avatar import _building_level, _top_levels

BARRACKS = ("Barracks", "Dark Barracks", "Siege Workshop", "Squad Barracks")
GROUPS = {"Dark Barracks": "dark", "Squad Barracks": "squad"}
FACTORIES = ("Spell Factory", "Dark Spell Factory")
UNFINISHED = ("Unused", "Prototype", "DEPRECATED")
HERO_SLOTS = ((13, 4), (11, 3), (8, 2), (4, 1))     # from this Town Hall on; as recorded battles have it, no table says
HATCHES = "Phoenix Egg"     # a pet of the table that is a stage of another
SPELL = ("Rage", "Healing", "Lightning")            # what a suggested army takes, the first there is


class Kind(NamedTuple):
    """One card of the army: the session method that places it and what it takes."""
    label: str
    method: str | None
    table: str
    name: str
    id: int
    count: int
    castle: bool = False


WAIT = Kind("wait", None, "", "", 0, 0)


def _count(town_hall: int, building: str) -> int:
    """How many of a building a Town Hall allows; the table names a number only where it changes."""
    rows = [r[0] for n, r in content.table("townhall_levels").items() if int(n) <= town_hall]
    return max((r.get(building) or 0 for r in rows), default=0)


def _at(building: str, town_hall: int) -> dict:
    level = _building_level(building, town_hall)
    return content.table("buildings")[building][level - 1] if level else {}


def _finished(name: str, row: dict) -> bool:
    return not row.get("DisableProduction") and not row.get("Deprecated") and not name.startswith(UNFINISHED)


def roster(town_hall: int) -> dict:
    """{"units", "sieges", "spells": [{"name", "level", "space", "group"}], "heroes": [{"name", "level", "equipment"}],
    "pets": [{"name", "level"}], "space": {"units", "spells", "sieges", "heroes"}} with every level at its highest."""
    originals = {r[0]["Replacement"]: r[0] for r in content.table("super_licences").values()}
    lab = _top_levels("characters", "Laboratory", "LaboratoryLevel", town_hall)
    spell_lab = _top_levels("spells", "Laboratory", "LaboratoryLevel", town_hall)
    units, sieges, spells = [], [], []
    for name, rows in content.table("characters").items():
        row, producer = rows[0], rows[0].get("ProductionBuilding")
        if producer not in BARRACKS or not _finished(name, row) or name not in lab:
            continue
        if (row.get("BarrackLevel") or 1) > _building_level(producer, town_hall) or (row.get("UnlockByTH") or 1) > town_hall:
            continue
        if name in originals and lab[originals[name]["Original"]] < originals[name]["MinOriginalLevel"]:
            continue
        if row.get("EnabledBySuperLicence") and name not in originals:
            continue
        group = "super" if name in originals else "event" if row.get("EnabledByCalendar") else GROUPS.get(producer, "elixir")
        level = sum((r.get("UpgradeLevelByTH") or 1) <= town_hall for r in rows[:lab[name]])
        entry = {"name": name, "level": max(level, 1), "space": row.get("HousingSpace") or 1, "group": group}
        (sieges if producer == "Siege Workshop" else units).append(entry)
    for name, rows in content.table("spells").items():
        row = rows[0]
        if row.get("ProductionBuilding") in FACTORIES and _finished(name, row) \
                and (row.get("SpellForgeLevel") or 1) <= _building_level(row["ProductionBuilding"], town_hall):
            spells.append({"name": name, "level": max(spell_lab[name], 1), "space": row.get("HousingSpace") or 1,
                           "group": "event" if row.get("EnabledByCalendar") else "elixir"})
    camps = _count(town_hall, "Army Camp") * (_at("Army Camp", town_hall).get("HousingSpace") or 0)
    return {"units": units, "sieges": sieges, "spells": spells, "heroes": _heroes(town_hall), "pets": _pets(town_hall),
            "space": {"units": camps, "spells": sum(_at(f, town_hall).get("HousingSpaceAlt") or 0 for f in FACTORIES),
                      "sieges": 1 if sieges else 0, "heroes": next((n for th, n in HERO_SLOTS if town_hall >= th), 0)}}


def _heroes(town_hall: int) -> list[dict]:
    smith, gear = _building_level("Blacksmith", town_hall), content.table("character_items")

    def item(name):
        return {"name": name, "level": max(sum(1 for r in gear[name] if (r.get("RequiredBlacksmithLevel") or 1) <= smith), 1)}
    out = []
    for name, rows in content.table("heroes").items():
        level = sum(1 for r in rows if (r.get("RequiredTownHallLevel") or 99) <= town_hall)
        if name.startswith("BB ") or not level:
            continue
        worn = [n.strip() for n in str(rows[0].get("DefaultItems") or "").split(";") if n.strip() in gear]
        out.append({"name": name, "level": level, "equipment": [item(n) for n in worn] if smith else []})
    return out


def _pets(town_hall: int) -> list[dict]:
    house, tops = _building_level("Pet House", town_hall), _top_levels("pets", "Pet House", "LaboratoryLevel", town_hall)
    return [{"name": n, "level": tops[n]} for n, rows in content.table("pets").items()
            if house and tops[n] and not rows[0].get("Deprecated") and n != HATCHES]


def suggest(has: dict) -> dict:
    """A plain army for a roster: its two sturdiest everyday troops, one kind of spell, and all the heroes it may bring."""
    sturdy = sorted((u for u in has["units"] if u["group"] == "elixir"), reverse=True,
                    key=lambda u: content.table("characters")[u["name"]][u["level"] - 1]["Hitpoints"] / u["space"] ** 0.5)[:2]
    units, room = {}, has["space"]["units"]
    for unit, share in zip(sturdy, (0.7, 1)):
        units[unit["name"]] = int(room * share) // unit["space"]
        room -= units[unit["name"]] * unit["space"]
    spells = {s["name"]: has["space"]["spells"] // s["space"] for s in has["spells"]}
    spell = next((n for n in SPELL if n in spells), None)
    return {"units": units, "sieges": {s["name"]: 1 for s in has["sieges"][:1]},
            "spells": {spell: spells[spell]} if spell else {},
            "heroes": [h["name"] for h in has["heroes"][:has["space"]["heroes"]]]}


def army(town_hall: int, choice: dict) -> dict:
    """A scenario army from {"units", "sieges", "spells": {name: count}, "heroes": [name]} at the highest levels."""
    has = roster(town_hall)
    levels = {t["name"]: t["level"] for t in has["units"] + has["sieges"] + has["spells"]}
    unknown = [n for key in ("units", "sieges", "spells") for n in choice.get(key) or {} if n not in levels]
    if unknown:
        raise ValueError("Town Hall %d has no %s" % (town_hall, ", ".join(unknown)))
    heroes = [h for h in has["heroes"] if h["name"] in (choice.get("heroes") or [])]
    pets = iter(has["pets"])

    def rows(key, name):
        return [{name: n, "count": int(c)} for n, c in (choice.get(key) or {}).items() if int(c) > 0]
    return {"town_hall": town_hall, "units": rows("units", "unit"), "sieges": rows("sieges", "unit"),
            "spells": rows("spells", "spell"),
            "troop_levels": {n: levels[n] for key in ("units", "sieges") for n in choice.get(key) or {}},
            "spell_levels": {n: levels[n] for n in choice.get("spells") or {}},
            "heroes": [{"hero": h["name"], "level": h["level"], "equipment": h["equipment"],
                        **({"pet": pet} if (pet := next(pets, None)) else {})} for h in heroes]}


def choice_of(brought: dict) -> dict:
    """What `army` takes, from a recorded battle's army."""
    return {**{key: {r[name]: r["count"] for r in brought[key] if isinstance(r[name], str)}
               for key, name in (("units", "unit"), ("sieges", "unit"), ("spells", "spell"))},
            "heroes": [h["hero"] for h in brought["heroes"]]}


def kinds(brought: dict) -> list[Kind]:
    """The cards of a scenario army, waiting first and the heroes' abilities last."""
    def card(method, table, name, count, **more):
        id = name if isinstance(name, int) else content.ids(table)[name]
        return Kind(str(name), method, table, str(name), id, count, **more)
    castle = (brought.get("clan_castle") or {}).get("units") or []
    heroes = [h["hero"] for h in brought.get("heroes") or []]
    return [WAIT, *(card("deploy", "characters", u["unit"], u["count"]) for u in brought.get("units") or []),
            *(card("deploy", "characters", u["unit"], u["count"]) for u in brought.get("sieges") or []),
            *(card("deploy", "characters", u["unit"], u["count"], castle=True) for u in castle if "unit" in u),
            *(card("hero", "heroes", h, 1) for h in heroes),
            *(card("spell", "spells", s["spell"], s["count"]) for s in brought.get("spells") or []),
            *(card("spell", "spells", s["spell"], s["count"], castle=True) for s in castle if "spell" in s),
            *(card("ability", "heroes", h, 1)._replace(label=h + " ability") for h in heroes)]


def left(cards: list[Kind], seen: dict) -> list[int]:
    """How many of each card are still to be placed, from an observation."""
    brought = seen["army"]
    own = dict(brought["units"]) | dict(brought["sieges"]) | dict(brought["spells"]) | {h: 1 for h in brought["heroes"]}
    castle = {id: count for id, _, count in brought["cc"]}
    return [0 if k.method in (None, "ability") else (castle if k.castle else own).get(k.id, 0) for k in cards]
