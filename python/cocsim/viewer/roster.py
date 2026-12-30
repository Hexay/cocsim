"""What an attacker of each Town Hall can bring, from the game's tables."""
import itertools

from cocsim import content
from cocsim.replay.avatar import _allowed, _building_level, _top_levels

BARRACKS = ("Barracks", "Dark Barracks", "Siege Workshop", "Squad Barracks")
GROUPS = {"Dark Barracks": "dark", "Squad Barracks": "squad"}
FACTORIES = ("Spell Factory", "Dark Spell Factory")
UNFINISHED = ("Unused", "Prototype", "DEPRECATED")
CASTLE = {"units": "HousingSpace", "spells": "HousingSpaceAlt", "sieges": "HousingSpaceSiege"}
HERO_SLOTS = ((13, 4), (11, 3), (8, 2), (4, 1))     # from this Town Hall on; as recorded battles have it, no table says
HATCHES = "Phoenix Egg"     # a pet of the table that is a stage of another
SPELL = ("Rage", "Healing", "Lightning")            # what a suggested army takes, the first there is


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
    """{"units", "sieges", "spells": [{"name", "level", "space", "group"}], "heroes": [{"name", "level", "equipment", "wears"}],
    "pets": [{"name", "level"}], "space": {"units", "spells", "sieges", "heroes"}, "castle": {"units", "spells", "sieges"}}
    with every level at its highest. `wears`: the equipment a hero starts with."""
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
    castle = _at("Clan Castle", town_hall)
    return {"units": units, "sieges": sieges, "spells": spells, "heroes": _heroes(town_hall), "pets": _pets(town_hall),
            "castle": {key: castle.get(column) or 0 for key, column in CASTLE.items()},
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
        can = [n for n, r in gear.items() if name in _allowed(r) and not r[0].get("Deprecated")
               and (r[0].get("RequiredBlacksmithLevel") or 1) <= smith]
        worn = [n.strip() for n in str(rows[0].get("DefaultItems") or "").split(";")]
        out.append({"name": name, "level": level, "equipment": [item(n) for n in can], "wears": [n for n in worn if n in can]})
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
            "heroes": [{"name": h["name"], "equipment": h["wears"], "pet": pet} for h, pet in
                       zip(has["heroes"][:has["space"]["heroes"]], itertools.chain((p["name"] for p in has["pets"]),
                                                                                   itertools.repeat(None)))],
            "castle": {"units": {}, "spells": {}, "sieges": {}}}
