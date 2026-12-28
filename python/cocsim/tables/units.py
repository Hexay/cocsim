"""Rows of the characters (troops, siege machines, defending units), heroes and pets."""
from cocsim.content import table
from cocsim.tables import guardians
from cocsim.tables.ability_ids import ability_pairs, split_list
from cocsim.tables.common import (
    UNIT_TABLES,
    entities,
    flag,
    gid_of,
    gids,
    hundredths,
    is_set,
    level_index,
    not_flag,
    num,
    per_level,
    scalars,
    spread,
    tile,
    tile_down,
    typed,
)
from cocsim.tables.items import item_row

# the simulator's own offsets for the per-level columns start here
LEVEL = 0x10700
LEVEL_COLUMNS = {
    **typed(num, {0x168: "Hitpoints", 0x170: "SecondaryTroopCnt", 0x180: "AttackCount", 0x190: "DieDamage",
                  0x350: "EvolveOnDamageDealt", 0x360: "EvolveTime", 0x460: "HeroDeathAbilityLevel",
                  0x7DC: "BunkerTroopCount2", 0x7E0: "BunkerTroopCount1"}),
    **typed(flag, {0x7F0: "AirTargets", 0x7F4: "GroundTargets"}),
    0x2B8: ("AuraSpell", gid_of("spells")), 0x2C0: ("AuraSpellLevel", level_index),
    0x330: ("EvolveToCharacter", gid_of("characters"))}
ABILITY_COUNT, ABILITY_GIDS, ABILITY_LEVELS = 0x3C0, 0x3C8, 0x3E0   # + i: ability i; its level counts from 1
HAS_ABILITY_LEVEL = 0x3D0       # any ability level above 0
DEATH_IMMORTAL_TIME = 0x7D8     # of the spell a hero's death ability casts
DEATH_SPELL = 0x810             # + 4i: that spell's DEATH_SPELL_COLUMNS
DEATH_SPELL_COLUMNS = ("Radius", "SpeedBoost", "SpeedBoost2", "DamageBoostPercent", "AttackSpeedBoost", "BoostTimeMS")
DEATH_SPELL_POISON = DEATH_SPELL + 0x18     # its first level's BoostLinkedToPoison
EXTRA_POWER_MAX = 0x540         # heroes: AbilityExtraPowerMaxLevel


def _has_bunker_troops(projectile):
    return flag(table("projectiles").get(projectile, [{}])[0].get("HasBunkerTroops"))


SCALAR_COLUMNS = {
    **typed(num, {
        0xE8: "UpgradeLevelByTH", 0x127: "CantBeEjected", 0x138: "BunkerDegenerationTime", 0x19C: "DieDamageDelay",
        0x240: "SpawnIdle", 0x280: "PushbackSpeed", 0x284: "PushbackAfterHit", 0x290: "PickNewTargetAfterPushback",
        0x292: "IsUnderground", 0x294: "UndergroundThreshold", 0x310: "FriendlyGroupWeight", 0x314: "EnemyGroupWeight",
        0x31C: "LoseHpPerTick", 0x320: "LoseHpInterval", 0x398: "WallMovementCost", 0x3A8: "DefenseBonus",
        0x3E0: "AvoidNoiseInAttackPositionSelection", 0x408: "ItemSlotCount", 0x420: "ForceRetaliation",
        0x436: "IgnoreDamageOnlyBoosts", 0x454: "SpawnDelay", 0x478: "CarriesMaster", 0x559: "HasAltMode",
        0x55A: "AltModeFlying"}),
    **typed(flag, {
        0x124: "DontSpawnSecondaryWhenEjected", 0x125: "IsSecondaryTroop", 0x129: "TriggersTraps",
        0x164: "SpawnAllianceTroopsWithBunkerTroops", 0x1A0: "DieDamageAffectsAir", 0x1A8: "NoDieDamageForSuicide",
        0x230: "IsFlying", 0x232: "IsJumper", 0x233: "IsTotem", 0x235: "NoClipping", 0x291: "RandomizeSecSpawnDist",
        0x318: "ScaleByTH", 0x434: "InheritHealthPercentage", 0x435: "InheritSpecialAbilities", 0x479: "RecallWithMaster"}),
    **typed(is_set, {0x118: "SecondaryTroop", 0x120: "SecondaryTroopPattern", 0x134: "BunkerTroops", 0x218: "TombStone",
                     0x428: "MergeToCharacter", 0x470: "HeroDeathAbilitySpell"}),
    **typed(tile, {0x198: "DieDamageRadius", 0x220: "Speed", 0x29C: "AutoMergeDistance", 0x43C: "AlertRadius",
                   0x450: "LeashLength"}),
    **typed(tile_down, {0x12C: "SecondarySpawnDist", 0x130: "SecondarySpawnOffset", 0x160: "BunkerSpawnDist",
                        0x438: "MaxSearchRadiusForDefender"}),
    **typed(gid_of("characters"), {0x7EC: "BunkerTroops", 0x7F8: "DefensiveTroop", 0x804: "SecondaryTroop"}),
    0x1A4: ("DeathShowTimeMS", lambda v: num(v) or 5000),
    0x319: ("Name", lambda v: int(any(n in str(v) for n in ("Golden Dragon", "MOMMA")))),
    0x31B: ("DoesNotOpenCC", not_flag),
    0x3A0: ("SpawnWhenDamaged", hundredths), 0x3A4: ("SpawnWhenDamaged", lambda v: int(num(v) > 0)),
    0x458: ("HeroDeathAbilityType", lambda v: {"ResurrectHero": 1, "SwitchHero": 2}.get(v, 0)),
    0x7FC: ("Projectile", _has_bunker_troops),
    0xC00003: ("ProductionBuilding", lambda v: int(v == "Siege Workshop"))}
LEVEL_COUNT, HEALER_WEIGHT, HITS_ALL_BUILDINGS, IS_GUARDIAN = 0xC8, 0xD8, 0x126, 0x234
BUNKER_TROOP_KINDS = 0x7E4
SECOND_BUNKER_TROOP = 0x7E8     # the troop named in the second level's row


def _death_spell(lv):
    """The spell row a hero's death ability casts, {} without one; a level past the spell's last is its last."""
    rows = table("spells").get(lv.get("HeroDeathAbilitySpell"))
    return rows[min(level_index(lv.get("HeroDeathAbilityLevel")), len(rows) - 1)] if rows else {}


def _has_ability_level(lv):
    return int(any(num(n) > 0 for n in split_list(lv.get("SpecialAbilitiesLevel"))))


def _level_row(levels):
    row = per_level(levels, LEVEL_COLUMNS)
    abilities = [ability_pairs(lv, "SpecialAbilities", "SpecialAbilitiesLevel", gids("special_abilities")) for lv in levels]
    row[ABILITY_COUNT] = [len(pairs) for pairs in abilities]
    row.update(spread(ABILITY_GIDS, [[gid for gid, _ in pairs] for pairs in abilities]))
    row.update(spread(ABILITY_LEVELS, [[index + 1 for _, index in pairs] for pairs in abilities]))
    row[HAS_ABILITY_LEVEL] = [_has_ability_level(lv) for lv in levels]
    cast = [_death_spell(lv) for lv in levels]
    row[DEATH_IMMORTAL_TIME] = [num(spell.get("ImmortalTime")) for spell in cast]
    for i, col in enumerate(DEATH_SPELL_COLUMNS):
        row[DEATH_SPELL + 4 * i] = [(tile if col == "Radius" else num)(spell.get(col)) for spell in cast]
    firsts = [table("spells").get(lv.get("HeroDeathAbilitySpell"), [{}])[0] for lv in levels]
    row[DEATH_SPELL_POISON] = [flag(first.get("BoostLinkedToPoison")) for first in firsts]
    return {LEVEL + off: values for off, values in row.items()}


def level_rows():
    """{id: {offset: [value per level]}}"""
    out = {}
    for name in UNIT_TABLES:
        for gid, levels in entities(name):
            out[gid] = {**item_row(levels), **_level_row(levels)}
            if name == "heroes":
                out[gid][EXTRA_POWER_MAX] = [num(lv.get("AbilityExtraPowerMaxLevel")) for lv in levels]
    return out


def _scalar_row(levels):
    lv = levels[0]
    weight = lv.get("HealerWeight")
    return {**scalars(lv, SCALAR_COLUMNS), LEVEL_COUNT: len(levels),
            HEALER_WEIGHT: num(lv.get("HousingSpace") if weight in (None, "") else weight),
            HITS_ALL_BUILDINGS: int(lv.get("AttackMultipleBuildings") is True and lv.get("SelfAsAoeCenter") is True),
            BUNKER_TROOP_KINDS: is_set(lv.get("BunkerTroops")) + is_set(lv.get("BunkerTroopCount2")),
            SECOND_BUNKER_TROOP: gids("characters").get(levels[1].get("BunkerTroops"), 0) if len(levels) > 1 else 0}


def scalar_rows():
    """{id: {offset: value}}"""
    guards = guardians.characters()
    return {gid: {**_scalar_row(levels), IS_GUARDIAN: int(gid in guards)}
            for name in UNIT_TABLES for gid, levels in entities(name)}
