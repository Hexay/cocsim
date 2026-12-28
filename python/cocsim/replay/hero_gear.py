"""The attacking heroes' equipment as damage and healing take it."""
from cocsim import content
from cocsim.replay.avatar import hero_kit


def _main_ability(levels, level, abilities):
    """The first MainAbilities entry of an item at `level` (1-based, the last filled cell past the end); 0 without one."""
    cells = [lv.get("MainAbilities") or "" for lv in levels]
    while cells and not cells[-1]:
        cells.pop()
    if not cells:
        return 0
    names = [s for s in str(cells[min(level - 1, len(cells) - 1)]).split(";") if s]
    return abilities.get(names[0], 0) if names else 0


def hero_gear(doc):
    """{"dps": [[hero id, each item's DPS]], "heal": [[hero id, [main ability id, HealOnActivation] per item]]}, None
    without equipment."""
    heroes, items, abilities = content.ids("heroes"), content.table("character_items"), content.ids("special_abilities")
    worn = [(heroes[h], k["equipment"]) for h, k in hero_kit(doc).items() if h in heroes and k["equipment"]]
    if not worn:
        return None
    return {"dps": [[gid, *[items[n][lv - 1].get("DPS") or 0 for n, lv in gear]] for gid, gear in worn],
            "heal": [[gid, *[[_main_ability(items[n], lv, abilities), items[n][lv - 1].get("HealOnActivation") or 0]
                             for n, lv in gear]] for gid, gear in worn]}
