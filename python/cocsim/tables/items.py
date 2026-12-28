"""Attack items: what a level of a troop, hero, pet, building or weapon fights with."""
from cocsim.tables.attack import damage_rows, timing_rows
from cocsim.tables.common import (
    PATTERNS,
    at_least_1,
    gid_of,
    gids,
    hundredths,
    is_set,
    minus_1,
    num,
    or_100,
    per_level,
    tile,
    typed,
)
from cocsim.tables.projectiles import list_columns, pulls_target

COLUMNS = {
    **typed(num, {
        0x14: "PrepareSpeed", 0xD0: "IncreasingDamage", 0xD1: "AirTargets", 0xD2: "GroundTargets", 0xD3: "MultiTargets",
        0xD4: "MultiHitsTarget", 0xD5: "TargetableByGroundAndAir", 0xD6: "SplashAirAndGround", 0xD7: "AltAirTargets",
        0xD8: "AltGroundTargets", 0xD9: "AltMultiTargets", 0xDA: "AltAttackMode", 0xDB: "SelfAsAoeCenter",
        0xDC: "PenetratingProjectile", 0xDD: "TargetGroups", 0xDE: "FightWithGroups", 0xDF: "CanAttackWhileMoving",
        0xE4: "PushbackTime", 0xE8: "PushbackHousingLimit", 0xF4: "AmmoCount", 0x104: "PreferredTargetNoTargeting",
        0x105: "SpawnOnAttack", 0x106: "PreventsHealing", 0x110: "Lv2SwitchTime", 0x114: "Lv3SwitchTime",
        0x118: "AlternatePickNewTargetDelay", 0x11C: "SpeedMod", 0x120: "StatusEffectTime", 0x128: "ShockwavePushStrength",
        0x12C: "ShockwaveArcLength", 0x130: "ShockwaveExpandRadius", 0x134: "TargetingConeAngle", 0x140: "Damage2Delay",
        0x150: "WakeUpSpeed", 0x154: "WakeUpSpace", 0x178: "SummonTroopCount", 0x17C: "SummonCooldown", 0x180: "SummonTime",
        0x184: "SummonLimit", 0x188: "SummonLifetimeLimit", 0x18C: "DiesWhenSpawnLimitReached", 0x19C: "SummonDelay",
        0x1A0: "ConsumeDebrisOnSummon", 0x1A4: "DebrisSummonCompletionTime", 0x1AC: "ProjectileBounces",
        0x1C0: "TargetGroupsMinWeight", 0x1CC: "BurstCount", 0x1D0: "BurstDelay", 0x1D4: "AltBurstCount",
        0x1D8: "AltBurstDelay", 0x1DC: "DummyProjectileCount", 0x1F0: "ChainAttackDepth", 0x1F4: "ChainAttackFactor",
        0x1F8: "ChainAttackDamageReductionPercent", 0x1FC: "ChainAttackDelay", 0x200: "ChainShootingDistance",
        0x208: "CombatActivationDelay", 0x20C: "RetractOnBattleStart", 0x210: "ActivateAfterSeconds",
        0x230: "DamageMultiplierPercent", 0x234: "FrostOnHitTime", 0x238: "FrostOnHitPercent",
        0x23C: "DamageReductionToStorages", 0x244: "DamagePermilHp", 0x248: "ImmuneToHealing", 0x249: "PreferHeroes",
        0x24A: "PreferMasterTarget", 0x24B: "SummonsInheritMaster", 0x24C: "RandomizeTarget",
        0x24D: "CustomTargetHitBuildingInRange", 0x24E: "ReflectsDamage", 0x250: "SpikeDamagePermilHp",
        0x25C: "RetargetAfterHit", 0x25D: "OnlyHealDamagedTargets", 0x25E: "UseHealthToHeal",
        0x25F: "TargetAlwaysValidDuringAttack", 0x260: "ChainAttackAllowMultipleChains",
        0x264: "UseHealthToHealPercentModifier", 0x268: "TargetKilledCooldownTimer", 0x10500: "HousingSpace"}),
    **typed(hundredths, {0x138: "Damage2", 0x144: "Damage2Min", 0x204: "ActivateCombatOnDamageTaken"}),
    **typed(at_least_1, {0xEC: "NumMultiTargets", 0xF0: "AltNumMultiTargets"}),
    **typed(tile, {
        0xC: "AttackRange", 0x10: "AltAttackRange", 0x2C: "DamageRadius", 0x30: "MinAttackRange", 0xE0: "Pushback",
        0x13C: "Damage2Radius", 0x148: "Damage2FalloffStart", 0x14C: "Damage2FalloffEnd", 0x1B8: "TargetGroupsRadius",
        0x1BC: "TargetGroupsRange", 0x1C4: "PenetratingRadius", 0x1C8: "PenetratingExtraRange", 0x1EC: "ChainAttackDistance",
        0x214: "ActivateCombatOnEnemyInRange", 0x10400: "PatrolRadius"}),
    0x170: ("SummonTroop", is_set), 0x11000: ("SummonTroop", gid_of("characters")), 0x198: ("SummonLevel", minus_1),
    0x1A8: ("SummonPattern", lambda v: PATTERNS.get(v, 0)), 0x240: ("HeroDamageMultiplier", or_100),
    # always a building class
    0x228: ("DamageMultiplierTarget", lambda v: gids("building_classes")[v] if v else 0),
    0x10000: ("Projectile", pulls_target), 0x10001: ("AltProjectile", pulls_target)}

TARGET_DAMAGE = 0x100
HEAD_START = 0x1E8      # how far into its attack an item starts on a new target, in ms
IMMUNITIES = 0x26C      # kinds of target the item cannot pick
IMMUNITY_BITS = {"TargetingImmunitySiegeMachines": 1, "TargetingImmunityOtherCharacters": 2, "TargetingImmunityTH_CC": 4,
                 "TargetingImmunityStorages": 8, "TargetingImmunityWalls": 0x10, "TargetingImmunityOtherBuildings": 0x20,
                 "TargetingImmunityHeroes": 0x40, "TargetingImmunityTotems": 0x80}


def _target_damage(lv):
    """Percent against the preferred target. Its column has two spellings: PreferredTargetDamageMod beside a
    PreferredTarget, else PreferedTargetDamageMod, whose 0 is 1."""
    if lv.get("PreferredTarget"):
        return num(lv.get("PreferredTargetDamageMod"))
    return num(lv.get("PreferedTargetDamageMod")) or 1


def _head_start(lv):
    """AttackSpeed less NewTargetAttackDelay; 0 without a delay or below 1 ms."""
    delay, speed = num(lv.get("NewTargetAttackDelay")), num(lv.get("AttackSpeed"))
    return 0 if delay == 0 or speed - delay < 1 else speed - delay


def item_row(levels):
    """{offset: [value per level]}"""
    return {**per_level(levels, COLUMNS), **list_columns(levels), **damage_rows(levels), **timing_rows(levels),
            TARGET_DAMAGE: [_target_damage(lv) for lv in levels], HEAD_START: [_head_start(lv) for lv in levels],
            IMMUNITIES: [sum(bit for col, bit in IMMUNITY_BITS.items() if lv.get(col) is True) for lv in levels]}
