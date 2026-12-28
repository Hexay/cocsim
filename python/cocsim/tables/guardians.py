"""Guardian rows: scalars, then one block of STEP bytes per level from LEVEL."""
from cocsim.content import table
from cocsim.tables.common import entities, flag, gids, level_index, num, scalars, tile_down, whole_tiles

SCALAR_COLUMNS = {0x68: ("Deprecated", flag), 0xBC: ("PatrolRadius", tile_down), 0xC0: ("isDefault", flag)}
LEVEL_COUNT = 0xB8
LEVEL, STEP = 0x1000, 0x20
CHARACTER = 0x0
LEVEL_COLUMNS = {0x4: ("CharacterLevels", level_index), 0x8: ("SpawnAmounts", lambda v: num(v) or 1),
                 0xC: ("ActivationRadius", whole_tiles), 0x10: ("LeapTimeMS", num), 0x14: ("LeapDistance", whole_tiles)}


def _character(lv):
    cell = lv.get("CharacterDatas")
    if ";" in str(cell):
        raise ValueError("a guardian of several characters is not supported: %s" % cell)
    return gids("characters").get(cell, 0)


def scalar_rows():
    """{id: {offset: value}}"""
    out = {}
    for gid, levels in entities("guardians"):
        out[gid] = {**scalars(levels[0], SCALAR_COLUMNS), LEVEL_COUNT: len(levels)}
        for i, lv in enumerate(levels):
            block = {CHARACTER: _character(lv), **scalars(lv, LEVEL_COLUMNS)}
            out[gid].update({LEVEL + STEP * i + off: v for off, v in block.items()})
    return out


def characters():
    """Ids of the characters of the guardians' last levels, deprecated guardians included."""
    return {gids("characters").get(levels[-1].get("CharacterDatas"), 0) for levels in table("guardians").values()} - {0}
