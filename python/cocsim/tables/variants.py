"""Building variant rows; a content version without the table has none. The building levels count from 1, as in the CSV."""
from cocsim import content
from cocsim.tables.ability_ids import ability_pairs
from cocsim.tables.common import entities, flag, gid_of, gids, num, scalars

COLUMNS = {0x68: ("Deprecated", flag), 0x70: ("Building", gid_of("buildings")), 0x78: ("MinBuildingLevel", num),
           0x7C: ("MaxBuildingLevel", num), 0xB0: ("RequiredCharacter", gid_of("characters")),
           0xB8: ("RequiredCharacterLevel", num)}
ABILITY_COUNT = 0x8C
ABILITIES = 0x1000      # + 2i: ability i's id, then its level index


def scalar_rows():
    """{id: {offset: value}}"""
    if not content.has_table("building_variants"):
        return {}
    out, abilities = {}, gids("special_abilities")
    for gid, levels in entities("building_variants"):
        pairs = [p for lv in levels for p in ability_pairs(lv, "SpecialAbilities", "SpecialAbilitiesLevel", abilities)]
        out[gid] = {**scalars(levels[0], COLUMNS), ABILITY_COUNT: len(pairs)}
        for i, (ability, level) in enumerate(pairs):
            out[gid].update({ABILITIES + 2 * i: ability, ABILITIES + 2 * i + 1: level})
    return out
