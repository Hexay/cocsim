"""Everything of the home village, attacking and defending, one battle each: none may raise `Unsupported`."""
import copy
from concurrent.futures import ThreadPoolExecutor

import pytest
from cocsim import Unsupported, content


def _battle(scenario, army, plan):
    s = copy.deepcopy(scenario)
    s["army"] = {"town_hall": 18, "units": [], "spells": [], "heroes": [], **army}
    s["plan"] = {"seed": 1, **plan}
    return s


def _tap(t_ms, x, y, **what):
    return {"t_ms": t_ms, "x": x * 1000, "y": y * 1000, **what}


def _available(first, event):
    return bool(first.get("EnabledByCalendar")) == event and not first.get("Deprecated")


def _troops(scenario, event=False):
    for name, rows in content.table("characters").items():
        first = rows[0]
        if not _available(first, event) or (first.get("DisableProduction") and not event):
            continue
        if not event and first.get("ProductionBuilding") not in ("Barracks", "Dark Barracks", "Siege Workshop", "Squad Barracks"):
            continue
        kind = "sieges" if first.get("ProductionBuilding") == "Siege Workshop" else "units"
        yield name, _battle(scenario, {kind: [{"unit": name, "count": 3}], "troop_levels": {name: len(rows)}},
                            {"deploys": [_tap(400 * i, 3.5, 18 + 3 * i, unit=name) for i in range(3)]})


def _spells(scenario, event=False):
    for name, rows in content.table("spells").items():
        first = rows[0]
        if not _available(first, event) or (first.get("DisableProduction") and not event):
            continue
        if not event and first.get("ProductionBuilding") not in ("Spell Factory", "Dark Spell Factory"):
            continue
        yield name, _battle(scenario, {"units": [{"unit": "Dragon", "count": 3}], "spells": [{"spell": name, "count": 1}],
                                       "troop_levels": {"Dragon": 4}, "spell_levels": {name: len(rows)}},
                            {"deploys": [_tap(400 * i, 3.5, 18 + 3 * i, unit="Dragon") for i in range(3)],
                             "spells": [_tap(9000, 14, 21, spell=name)]})


def _hero(scenario, hero, **more):
    levels = len(content.table("heroes")[hero])
    return _battle(scenario, {"heroes": [{"hero": hero, "level": levels, **more}]},
                   {"heroes": [_tap(0, 3.5, 21, hero=hero)], "abilities": [{"t_ms": 12_000, "hero": hero}]})


def _gear(scenario):
    for name, rows in content.table("character_items").items():
        heroes = [h for h in str(rows[0].get("AllowedCharacters") or "").split(";") if h in content.ids("heroes")]
        if heroes and not name.startswith("UNUSED") and not rows[0].get("Deprecated"):
            yield name, _hero(scenario, heroes[0], equipment=[{"name": name, "level": len(rows)}])


def _pets(scenario):
    for name, rows in content.table("pets").items():
        if not rows[0].get("Deprecated"):
            yield name, _hero(scenario, "Barbarian King", pet={"name": name, "level": len(rows)})


def _defended(scenario, **base):
    """Heavy ground and air troops against the village with something added to it."""
    army = {"units": [{"unit": "PEKKA", "count": 4}, {"unit": "Dragon", "count": 4}],
            "troop_levels": {"PEKKA": 12, "Dragon": 12}}
    s = _battle(scenario, army, {"deploys": [_tap(300 * i, 3.5, 12 + 2.5 * i, unit=("PEKKA", "Dragon")[i % 2])
                                             for i in range(8)]})
    for key, rows in base.items():
        s["base"][key] = s["base"].get(key, []) + rows if key in ("buildings", "traps") else rows
    return s


def _buildings(scenario):
    for name, rows in content.table("buildings").items():
        if name.startswith(("BB ", "Goblin", "Unused")) or rows[0].get("BuildingClass") not in ("Defense", "Resource", "Army"):
            continue
        if any(b["name"] == name for b in scenario["base"]["buildings"]) or rows[0].get("Deprecated"):
            continue
        yield name, _defended(scenario, buildings=[{"name": name, "level": len(rows), "x": 9, "y": 21}])


def _crafted(scenario):
    modules, archetypes = content.table("seasonal_defense_modules"), content.table("seasonal_defense_archetypes")
    for name in [r["Archetypes"] for season in content.table("seasonal_defense").values() for r in season]:
        crafted = {"name": name, "modules": [len(modules[m]) for m in archetypes[name][0]["Modules"].split(";")]}
        yield name, _defended(scenario, buildings=[{"name": "Crafting Station", "level": 1, "x": 9, "y": 21, "crafted": crafted}])


def _traps(scenario, event=False):
    for name, rows in content.table("traps").items():
        if not name.startswith("BB ") and _available(rows[0], event):
            yield name, _defended(scenario, traps=[{"name": name, "level": len(rows), "x": 9, "y": y} for y in (15, 21, 24)])


def _defending_heroes(scenario):
    for name in content.table("heroes"):
        levels = len(content.table("heroes")[name])
        yield name, _defended(scenario, heroes=[{"hero": name, "level": levels, "x": 9, "y": 21}])


def _defending_castle(scenario):
    for name, battle in _troops(scenario):
        if not battle["army"].get("sieges") and not content.table("characters")[name][0].get("Squad"):
            rows = content.table("characters")[name]
            yield name, _defended(scenario, clan_castle=[{"unit": name, "level": len(rows), "count": 3}])


def _events(scenario):
    for items in (_troops, _spells, _traps):
        yield from items(scenario, event=True)


@pytest.mark.parametrize("battles", [_troops, _spells, _gear, _pets, _buildings, _crafted, _traps, _defending_heroes,
                                     _defending_castle, _events])
def test_everything_plays(simulator, scenario, battles):
    with content.using(simulator.version):
        rows = list(battles(scenario))

    def play(row):
        try:
            simulator.run(row[1])
        except Unsupported as e:
            return row[0], str(e)
        return None
    with ThreadPoolExecutor(4) as pool:
        failed = dict(filter(None, pool.map(play, rows)))
    names = {name for name, _ in rows}
    assert names, "the tables list nothing"
    assert not failed
