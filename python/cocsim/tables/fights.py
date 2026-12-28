"""What can still win a battle: the units, abilities and spells that keep it going once everything is deployed."""
from cocsim.content import table
from cocsim.tables import ability_row
from cocsim.tables.ability_ids import split_list
from cocsim.tables.common import UNIT_TABLES, entities, gids, num

# bit 0: without counting a unit's abilities or a spell's graveyard, bit 1: with them
FIGHTS = 0x10E00
DAMAGE = 0x24


def _spell(name, level, graveyard=True):
    levels = table("spells").get(name)
    if not levels:
        return False
    first, at = levels[0], levels[min(level, len(levels) - 1)]
    raises = num(at.get("GraveyardHousing")) > 0 and num(first.get("GraveyardUnitHousing")) > 0
    return bool((graveyard and raises) or num(first.get("Damage")) > 0 or num(first.get("BuildingDamagePermil")) > 0
                or at.get("SummonTroop") or num(at.get("ResurrectHitpointPercentage")) > 0)


def _ability(name, level):
    levels = table("special_abilities").get(name)
    if not levels:
        return False
    words, references, _, _ = ability_row.row(levels, level)
    # Damage, DPS, ExtraDamageFlat, DieDamage; IncreasingDamage, ReflectsDamage; SpawnedTroop
    if any(words[off][1] > 0 for off in (0x20, 0x1C, 0x8C, 0x6C)) or words[0x178][1] or words[0x25E][1] or references[0x2C8][1]:
        return True
    given, aura, own = (references[off][1] for off in (0x240, 0x148, 0x150))
    return bool((given and _ability(given, words[0x248][1])) or (aura and _spell(aura, words[0x164][1]))
                or (own and _spell(own, words[0x160][1])))


def _unit(levels, level, damage):
    first, lv = levels[0], levels[level]
    plain = bool((lv.get("IsTotem") is not True and damage >= 0) or first.get("SecondaryTroop") or first.get("Squad")
                 or lv.get("EvolveToCharacter"))
    names, at = split_list(lv.get("SpecialAbilities")), split_list(lv.get("SpecialAbilitiesLevel"))
    kit = any(_ability(name, int(at[i]) - 1 if i < len(at) else 0) for i, name in enumerate(names))
    return int(plain) | 2 * int(plain or kit)


def add_fights(data):
    """Adds the FIGHTS column to the per-level rows of the units, abilities and spells."""
    for name in UNIT_TABLES:
        for gid, levels in entities(name):
            data[gid][FIGHTS] = [_unit(levels, i, damage) for i, damage in enumerate(data[gid][DAMAGE])]
    for name, gid in gids("special_abilities").items():
        data[gid][FIGHTS] = [int(_ability(name, i)) for i in range(len(table("special_abilities")[name]))]
    for name, gid in gids("spells").items():
        data[gid][FIGHTS] = [int(_spell(name, i, False)) | 2 * int(_spell(name, i)) for i in range(len(table("spells")[name]))]
