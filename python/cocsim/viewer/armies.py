"""A battle's army: from what a person chose to a scenario army, and from that to the cards placed one by one.

A choice is {"units", "sieges", "spells": {name: count}, "heroes": [{"name", "equipment": [name], "pet": name or None}],
"castle": {"units", "sieges", "spells"}}; "castle" is what the clan gave."""
from typing import NamedTuple

from cocsim import content
from cocsim.viewer.roster import roster

COUNTED = {"units": "unit", "sieges": "unit", "spells": "spell"}
WORN = 2        # pieces of equipment


class Kind(NamedTuple):
    """One card of the army: the session method that places it and what it takes."""
    label: str
    method: str | None
    table: str
    name: str
    id: int
    count: int
    level: int = 1
    castle: bool = False


WAIT = Kind("wait", None, "", "", 0, 0)


def _levels(has: dict, choice: dict) -> dict[str, dict[str, int]]:
    """The level of everything counted in `choice`."""
    levels = {key: {t["name"]: t["level"] for t in has[key]} for key in COUNTED}
    unknown = [n for key in COUNTED for n in choice.get(key) or {} if n not in levels[key]]
    if unknown:
        raise ValueError("this Town Hall has no %s" % ", ".join(unknown))
    return {key: {n: levels[key][n] for n in choice.get(key) or {}} for key in COUNTED}


def _hero(has: dict, chosen: dict) -> dict:
    hero = next((h for h in has["heroes"] if h["name"] == chosen["name"]), None)
    if not hero:
        raise ValueError("this Town Hall has no %s" % chosen["name"])
    worn, pet = chosen.get("equipment") or [], chosen.get("pet")
    items = {i["name"]: i for i in hero["equipment"]}
    pets = {p["name"]: p for p in has["pets"]}
    if len(worn) > WORN or len(set(worn)) < len(worn) or not items.keys() >= set(worn):
        raise ValueError("%s can't wear %s" % (hero["name"], ", ".join(worn)))
    if pet and pet not in pets:
        raise ValueError("this Town Hall has no %s" % pet)
    return {"hero": hero["name"], "level": hero["level"], "equipment": [items[n] for n in worn],
            **({"pet": pets[pet]} if pet else {})}


def army(town_hall: int, choice: dict) -> dict:
    """The scenario army of a choice, at the highest levels."""
    has, castle = roster(town_hall), choice.get("castle") or {}
    own, given = _levels(has, choice), _levels(has, castle)
    # all of them: squads and the Siege Barracks bring troops that are not in the choice
    trained = {t["name"]: t["level"] for t in has["units"] + has["sieges"]}
    if any((castle.get("units") or {}).values()) and not own["sieges"] and not given["sieges"]:
        raise ValueError("Clan Castle troops need a siege machine to carry them")
    heroes = [_hero(has, h) for h in choice.get("heroes") or []]
    pets = [h["pet"]["name"] for h in heroes if "pet" in h]
    if len(set(pets)) < len(pets):
        raise ValueError("a pet can go with one hero only")

    def rows(chosen, key, levels=None):
        return [{COUNTED[key]: n, "count": int(c), **({"level": levels[key][n]} if levels else {})}
                for n, c in (chosen.get(key) or {}).items() if int(c) > 0]
    return {"town_hall": town_hall, **{key: rows(choice, key) for key in COUNTED},
            "troop_levels": trained, "spell_levels": own["spells"], "heroes": heroes,
            "clan_castle": {"units": [r for key in COUNTED for r in rows(castle, key, given)],
                            "capacity": has["castle"]["units"]}}


def choice_of(brought: dict) -> dict:
    """What `army` takes, from a recorded battle's army."""
    castle = (brought.get("clan_castle") or {}).get("units") or []

    def counts(rows, name, among=lambda n: True):
        return {r[name]: r["count"] for r in rows if isinstance(r.get(name), str) and among(r[name])}
    return {**{key: counts(brought[key], name) for key, name in COUNTED.items()},
            "heroes": [{"name": h["hero"], "equipment": [i["name"] for i in h["equipment"]], "pet": h.get("pet", {}).get("name")}
                       for h in brought["heroes"]],
            "castle": {"units": counts(castle, "unit", lambda n: not _is_siege(n)), "spells": counts(castle, "spell"),
                       "sieges": counts(castle, "unit", _is_siege)}}


def _is_siege(unit) -> bool:
    name = content.names("characters").get(unit) if isinstance(unit, int) else unit
    return content.table("characters")[name][0].get("ProductionBuilding") == "Siege Workshop"


def kinds(brought: dict) -> list[Kind]:
    """The cards of a scenario army, waiting first and the heroes' abilities last. One stands for the units that a Recall
    or a hero's portal took off the map. The Clan Castle's troops are "carried" by
    a siege machine, not placed."""
    levels = {**(brought.get("troop_levels") or {}), **{h["hero"]: h.get("level") for h in brought.get("heroes") or []}}

    def card(method, table, name, count, level=None, **more):
        id = name if isinstance(name, int) else content.ids(table)[name]
        return Kind(str(name), method, table, str(name), id, count, level or levels.get(name) or 1, **more)
    castle = (brought.get("clan_castle") or {}).get("units") or []
    heroes = [h["hero"] for h in brought.get("heroes") or []]
    return [WAIT, *(card("deploy", "characters", u["unit"], u["count"], u.get("level")) for u in brought.get("units") or []),
            *(card("deploy", "characters", u["unit"], u["count"], u.get("level")) for u in brought.get("sieges") or []),
            *(card("deploy" if _is_siege(u["unit"]) else "carried", "characters", u["unit"], u["count"], u.get("level"),
                   castle=True)
              for u in castle if "unit" in u),
            *(card("hero", "heroes", h, 1) for h in heroes),
            *(card("spell", "spells", s["spell"], s["count"]) for s in brought.get("spells") or []),
            *(card("spell", "spells", s["spell"], s["count"], castle=True) for s in castle if "spell" in s),
            Kind("Recalled troops", "redeploy", "spells", "Recall", content.ids("spells")["Recall"], 0),
            *(card("ability", "heroes", h, 1)._replace(label=h + " ability") for h in heroes)]


def next_recalled(seen: dict) -> list[list[int]]:
    """The rows of the units placed again together next: the oldest recall's."""
    return [r for r in seen["recalled"] if r[:2] == seen["recalled"][0][:2]]


def left(cards: list[Kind], seen: dict) -> list[int]:
    """How many of each card can still be placed, from an observation. The first siege machine placed is the only one."""
    brought = seen["army"]
    own = dict(brought["units"]) | dict(brought["sieges"]) | dict(brought["spells"]) | {h: 1 for h in brought["heroes"]}
    castle = {id: count for id, _, count in brought["cc"]}
    def count(card):
        if card.method == "redeploy":
            return len(next_recalled(seen))
        return 0 if card.method in (None, "ability") else (castle if card.castle else own).get(card.id, 0)
    counts = [count(k) for k in cards]
    sieges = [i for i, k in enumerate(cards) if k.method == "deploy" and _is_siege(k.id)]
    if any(counts[i] < cards[i].count for i in sieges):
        counts = [0 if i in sieges else n for i, n in enumerate(counts)]
    return counts
