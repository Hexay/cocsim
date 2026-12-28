"""The defending heroes' flags: heroes patrol round them."""
from cocsim import content
from cocsim.replay.layout import flag_hero

DEFAULT_SIZE = (2, 2)


def flag_sizes():
    """{hero flag id: (width, height) in tiles}."""
    rows = content.table("hero_flags")
    return {gid: (rows[name][0].get("Width") or 0, rows[name][0].get("Height") or 0)
            for gid, name in content.names("hero_flags").items()}


def hero_flags(doc):
    """{"flags": [[hero id, tile x, tile y, width, height]], "town_hall_lvl": the defender's}, None without flags."""
    level, sizes = doc["level"], flag_sizes()
    rows = [[flag_hero(level, f), f["x"], f["y"], *sizes.get(f["data"], DEFAULT_SIZE)]
            for f in level.get("heroFlags") or [] if flag_hero(level, f)]
    return {"flags": rows, "town_hall_lvl": doc["defender"].get("town_hall_lvl")} if rows else None
