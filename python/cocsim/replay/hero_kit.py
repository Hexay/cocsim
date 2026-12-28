"""The attacking heroes as they are placed: level, mode, equipment and pet."""
from cocsim import content
from cocsim.replay.avatar import alt_heroes, hero_kit
from cocsim.tables.ability_ids import split_list


def _cell(levels, column, level):
    """A list column at level index `level`; past the last filled cell, that cell."""
    cells = [lv.get(column) for lv in levels]
    while cells and cells[-1] in (None, ""):
        cells.pop()
    return split_list(cells[min(level, len(cells) - 1)]) if cells else []


def _int(levels, column, level):
    return int(levels[min(level, len(levels) - 1)].get(column) or 0)


def _abilities(levels, level, ids):
    out = []
    for names_column, levels_column in (("MainAbilities", "MainAbilityLevels"), ("ExtraAbilities", "ExtraAbilityLevels")):
        at = _cell(levels, levels_column, level)
        out += [[ids.get(n, 0), int(at[i]) - 1 if i < len(at) else 0]
                for i, n in enumerate(_cell(levels, names_column, level))]
    return out


def hero_levels(doc):
    """{hero id: level index} heroes are placed at: with a hero boost, the highest their Town Hall allows."""
    a = doc["attacker"]
    # a level 1 hero has a state but no upgrade row
    own = {**{h["id"]: 0 for h in a.get("hero_states") or []}, **{h["id"]: h["cnt"] for h in a.get("hero_upgrade") or []}}
    if not (a.get("m_consumableMaxOutHeroes") or a.get("booster_hp")):
        return own
    town_hall = (a.get("town_hall_lvl") or 0) + 1
    rows, names = content.table("heroes"), content.names("heroes")
    out = {}
    for gid, level in own.items():
        needs = [r.get("RequiredTownHallLevel") or 0 for r in rows.get(names.get(gid), [])]
        top = len(needs) - 1
        while top > level and needs[top] > town_hall:
            top -= 1
        out[gid] = max(top, level)
    return out


def hero_kits(doc):
    """[{"hero": id, "mode": 0 | 1, "items": [[id, level index, HitPoints, Speed, AttackSpeedPercentage, abilities]],
    "pet": [id, level index] or None, "town_hall"}]"""
    a, kits, alt = doc["attacker"], hero_kit(doc), alt_heroes(doc)
    heroes, item_ids, pet_ids, abilities = (content.ids(t) for t in ("heroes", "character_items", "pets", "special_abilities"))
    items = content.table("character_items")
    town_hall, rows = a.get("town_hall_lvl") or 0, []

    def worn(name, lv):
        levels = items[name]
        return [item_ids[name], lv, _int(levels, "HitPoints", lv), _int(levels, "Speed", lv),
                _int(levels, "AttackSpeedPercentage", lv), _abilities(levels, lv, abilities)]
    for hero in [*kits, *(alt - set(kits))]:
        if hero not in heroes:
            continue
        kit = kits.get(hero, {"equipment": []})
        gear = sorted((worn(name, level - 1) for name, level in kit["equipment"]), key=lambda i: i[0])
        pet = [pet_ids[kit["pet"][0]], kit["pet"][1] - 1] if kit.get("pet") else None
        # a pet being upgraded stays home
        rows.append({"hero": heroes[hero], "mode": int(hero in alt), "items": gear, "town_hall": town_hall,
                     "pet": pet if pet and pet[0] != a.get("upg_pet") else None})
    return rows
