"""Trap rows."""
from cocsim.tables.common import (
    entities,
    flag,
    gid_of,
    hundredths,
    is_set,
    minus_1,
    num,
    per_level,
    scalars,
    tile,
    tile_down,
    typed,
)

LEVEL_COLUMNS = {
    **typed(num, {0x160: "DurationMS", 0x1B8: "NumSpawns", 0x208: "EjectHousingLimit", 0x278: "MaxProjectileCount"}),
    # the part of the damage that is left, in percent
    **typed(lambda v: min(100, max(0, 100 - num(v))), {
        0x2D0: "HeroDamageReductionPercent", 0x2D4: "PetDamageReductionPercent", 0x2D8: "SiegeDamageReductionPercent"}),
    0x1C0: ("SpawnLvl", minus_1), 0x1D0: ("Damage", hundredths), 0x1D8: ("DamageRadius", tile),
    0x270: ("Projectile", gid_of("projectiles"))}
# the first level's value at every level
REPEATED_COLUMNS = {
    **typed(num, {0x1C8: "AirTrigger", 0x1C9: "GroundTrigger", 0x1FD: "AttemptEjectBeforeDamage",
                  0x220: "MinTriggerHousingLimit", 0x28C: "PushbackTime", 0x290: "PushbackHousingLimit",
                  0x2B4: "RadialThrowDistance", 0x2BC: "RadialThrowPushTimeOverride", 0x2C4: "TargetHighestHousing",
                  0x2C6: "HasAltMode"}),
    **typed(tile, {0x200: "EjectRadius", 0x288: "Pushback", 0x2B8: "RadialThrowRadius"}),
    0x1F0: ("PreferredTarget", is_set)}
HAS_ABILITY, PICK_RANGE = 0x180, 0x280

SCALAR_COLUMNS = {
    **typed(num, {0xB8: "Width", 0xBC: "Height", 0xC4: "DirectionCount", 0x210: "SpeedMod", 0x214: "DamageMod",
                  0x218: "HitCnt", 0x21C: "HitDelayMS", 0x2A8: "TimeBetweenSpawnsMs", 0x2AC: "SpawnInitialDelayMs"}),
    **typed(flag, {0x1E0: "PenetratingProjectile", 0x1FE: "EjectVictims"}),
    **typed(gid_of("characters"), {0x298: "SpawnedCharGround", 0x2A0: "SpawnedCharAir"}),
    0xC0: ("TriggerRadius", tile_down), 0x228: ("Spell", gid_of("spells")),
    # frames, 24 a second
    0x284: ("ActionFrame", lambda v: num(v, 1000) // 24),
    0x2CC: ("FadeTimeMS", lambda v: num(v) if num(v) > 0 else 1000),
    0x300: ("TriggerTickModulo", lambda v: max(0, num(v)))}
LEVEL_COUNT = 0xC8


def _has_ability(lv):
    return int(bool(lv.get("SpecialAbilities")) and num(lv.get("SpecialAbilitiesLevel")) > 0)


def _pick_range(lv):
    """MaxTargetRange when positive, else twice TriggerRadius."""
    longest = tile(lv.get("MaxTargetRange"))
    return longest if longest > 0 else 2 * tile(lv.get("TriggerRadius"))


def level_rows():
    """{id: {offset: [value per level]}}"""
    return {gid: {**per_level(levels, LEVEL_COLUMNS), **per_level(levels[:1] * len(levels), REPEATED_COLUMNS),
                  HAS_ABILITY: [_has_ability(lv) for lv in levels], PICK_RANGE: [_pick_range(levels[0])]}
            for gid, levels in entities("traps")}


def scalar_rows():
    """{id: {offset: value}}"""
    return {gid: {**scalars(levels[0], SCALAR_COLUMNS), LEVEL_COUNT: len(levels)} for gid, levels in entities("traps")}
