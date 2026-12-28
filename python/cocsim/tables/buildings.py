"""Building rows, and those of the building classes."""
from cocsim.content import table
from cocsim.tables import supercharges, weapons
from cocsim.tables.ability_ids import ability_pairs
from cocsim.tables.common import (
    entities,
    flag,
    gid_of,
    gids,
    is_set,
    num,
    per_level,
    scalars,
    spread,
    tile_down,
    typed,
)
from cocsim.tables.items import item_row

# the simulator's own offsets for the per-level columns start here
LEVEL = 0x10800
LEVEL_COLUMNS = {
    **typed(num, {0xE0: "HousingSpace", 0xE8: "HousingSpaceAlt", 0xF0: "HousingSpaceSiege", 0x2F0: "Hitpoints",
                  0x320: "RegenTime", 0x360: "UnitProduction", 0x418: "DefenceTroopLevel", 0x420: "DefenceTroopCount"}),
    **typed(gid_of("characters"), {0x408: "DefenceTroopCharacter", 0x410: "DefenceTroopCharacter2"}),
    **typed(gid_of("weapons"), {0x478: "Weapon", 0x540: "UnlockWeaponMode"}),
    0x128: ("HousesGuardians", flag)}
ABILITY_COUNT = 0x5B0
ABILITY_GIDS, ABILITY_LEVELS = 0x12200, 0x12220     # + i: ability i
HIT_SPELL, DIE_DAMAGE = 0x168, 0x10A00

SCALAR_COLUMNS = {
    **typed(num, {0x74: "VillageType", 0xB4: "Width", 0xB8: "Height", 0xBC: "BuildingW", 0x10C: "DieDamageDelay",
                  0x11F: "Blacksmith", 0x122: "NeedsAim"}),
    **typed(flag, {0x11C: "Hidden", 0x11D: "Locked", 0x11E: "Bunker", 0x120: "HeroTavern", 0x121: "SeasonalDefense",
                   0x131: "IsHeroBarrack", 0x133: "ShareHeroCombatData"}),
    **typed(is_set, {0xA0: "AOESpell", 0x1F0: "ProducesResource", 0x390: "HeroType", 0x4F0: "SpellOnNearbyDamage",
                     0x550: "PartsLayout"}),
    **typed(tile_down, {0xB0: "TriggerRadius", 0x108: "DieDamageRadius"}),
    **typed(gid_of("building_classes"), {0x370: "BuildingClass", 0x380: "SecondaryTargetingClass",
                                         0x388: "ActivatedCombatAddBuildingClass"}),
    0x114: ("ArmySlotType", lambda v: {"Normal": 1, "Reinforcement": 2}.get(v, 0)),
    0x123: ("UpgradesUnitType", lambda v: int(v == "UNIT")), 0x124: ("UpgradesUnitType", lambda v: int(v == "PET")),
    0x3CC: ("TurnSpeed", lambda v: num(v) or 500)}
IS_WALL = 0x3700071
# offset -> building classes, one of which is the building's class or an ancestor of it
CLASS_FLAGS = {0x3700072: ("Town Hall",), 0x3700073: ("BB Builder Hall",), 0x3700074: ("Worker", "Worker2")}
IS_STORAGE, IS_MAIN_STORAGE = 0x2F80000, 0x2F80001  # of any resource; of gold, elixir or dark elixir


def _abilities(levels):
    lists = [ability_pairs(lv, "SpecialAbilities", "SpecialAbilitiesLevel", gids("special_abilities")) for lv in levels]
    return {LEVEL + ABILITY_COUNT: [len(pairs) for pairs in lists],
            **spread(ABILITY_GIDS, [[gid for gid, _ in pairs] for pairs in lists]),
            **spread(ABILITY_LEVELS, [[index for _, index in pairs] for pairs in lists])}


def level_rows():
    """{id: {offset: [value per level]}}"""
    return {gid: {**item_row(weapons.armed_levels(levels)), **weapons.death_columns(levels),
                  DIE_DAMAGE: [num(lv.get("DieDamage")) for lv in levels],
                  HIT_SPELL: [is_set(lv.get("HitSpell")) for lv in levels],
                  **{LEVEL + off: values for off, values in per_level(levels, LEVEL_COLUMNS).items()},
                  **_abilities(levels), **supercharges.level_columns(levels)}
            for gid, levels in entities("buildings")}


def _is_class(name, wanted):
    while name and name not in wanted:
        name = table("building_classes").get(name, [{}])[0].get("ParentClass")
    return int(name in wanted)


def _stores(lv, resources):
    return int(any(num(lv.get("MaxStored" + r)) > 0 for r in resources))


def _scalar_row(levels):
    lv = levels[0]
    resources = [col.removeprefix("MaxStored") for col in lv if col.startswith("MaxStored")]
    return {**scalars(lv, SCALAR_COLUMNS), IS_WALL: int(lv.get("BuildingClass") == "Wall"),
            **{off: _is_class(lv.get("BuildingClass"), wanted) for off, wanted in CLASS_FLAGS.items()},
            IS_STORAGE: _stores(lv, resources), IS_MAIN_STORAGE: _stores(lv, ("Gold", "Elixir", "DarkElixir")),
            **supercharges.scalar_columns(levels)}


def scalar_rows():
    """{id: {offset: value}}"""
    return {gid: _scalar_row(levels) for gid, levels in entities("buildings")}


def class_rows():
    """{class id: {offset: value}}: its own id, whether it is the walls, whether it is any building, its parent."""
    ids = gids("building_classes")
    return {gid: {0x18: gid, 0x71: int(name == "Wall"), 0x7A: int(name == "Any Building"),
                  0x80: ids.get(table("building_classes")[name][0].get("ParentClass"), 0)} for name, gid in ids.items()}
