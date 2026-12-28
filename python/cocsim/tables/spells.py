"""Spell rows, with the troops a spell summons."""
from cocsim.content import table
from cocsim.tables.ability_ids import split_list
from cocsim.tables.common import (
    entities,
    flag,
    gid_of,
    hundredths,
    is_set,
    level_index,
    minus_1,
    num,
    or_100,
    per_level,
    percent,
    scalars,
    spread,
    tile,
    typed,
)

LEVEL_COLUMNS = {
    **typed(num, {
        0x118: "TroopDamagePermil", 0x120: "BuildingDamagePermil", 0x128: "ExecuteHealthPermil", 0x130: "DamagePermilMin",
        0x138: "PreferredDamagePermilMin", 0x140: "BoostTimeMS", 0x148: "SpeedBoost", 0x150: "SpeedBoost2",
        0x158: "DamageBoostPercent", 0x160: "DuplicateHousing", 0x178: "NumberOfHits", 0x188: "TimeBetweenHitsMS",
        0x190: "JumpBoostMS", 0x198: "HousingLimit", 0x1A8: "BuildingDamageBoostPercent", 0x1B0: "ShieldProjectileSpeed",
        0x1B8: "ShieldProjectileDamageMod", 0x1C0: "ChangeTeamTime", 0x1C8: "InvisibilityTime", 0x248: "FreezeTimeMS",
        0x250: "FreezeOuterTimeMS", 0x2B8: "ExtraHealthPermil", 0x2C0: "ExtraHealthMin", 0x2C8: "ExtraHealthMax",
        0x2D8: "AttackSpeedBoost", 0x2E8: "ImmortalTime", 0x2F0: "ShieldTime", 0x2F8: "ShieldProtectionPercent",
        **{0x358 + 8 * i: f"TornadoForce{i + 1}" for i in range(5)},
        **{0x380 + 8 * i: f"TornadoForceAir{i + 1}" for i in range(5)},
        0x3A8: "TornadoRotationSpeed", 0x3B0: "TornadoSpeedTowardsCenter", 0x3B8: "TornadoInnerRadius",
        0x238: "DebrisCountLimit",
        0x3C0: "TornadoInnerForcePercent", 0x3C8: "TornadoOuterForcePercent", 0x3F0: "StunTimeMS", 0x418: "RecallHousing",
        0x420: "GraveyardHousing", 0x490: "ResurrectHitpointPercentage"}),
    **typed(hundredths, {0x108: "Damage", 0x110: "MinDamage", 0x2D0: "PoisonDPS"}),
    **typed(tile, {0x170: "Radius", 0x180: "RandomRadius"}),
    **typed(is_set, {0x1F0: "ChargingEffect", 0x300: "SummonTroop"}),
    0x258: ("FreezePercent", lambda v: percent(v) or 100), 0x260: ("MinFreezePercent", percent),
    0x400: ("GivenSpecialAbilityLevel", minus_1), 0x440: ("ChainSpell", gid_of("spells")),
    0x450: ("ChainSpellLevel", level_index)}

# of the first level
SCALAR_COLUMNS = {
    **typed(num, {
        0x268: "DeployEffect2Delay", 0x26C: "HitTimeMS", 0x270: "DeployTimeMS", 0x274: "ChargingTimeMS",
        0x27C: "RandomRadiusAffectsOnlyGfx", 0x2E2: "ScaleDeployEffects", 0x2E3: "SnapToGrid", 0x350: "ScaleByTH",
        0x3D0: "PauseCombatComponentsMs", 0x3D8: "ShrinkReduceSpeedRatio", 0x3DC: "ShrinkHitpointsRatio", 0x3E0: "ConeAngle",
        0x3E8: "FalloffDamageNotAppliedInsideMinRadius", 0x3E9: "DestroyWalls", 0x410: "HideImmunityVFX",
        0x438: "GraveyardUnitHousing", 0x48C: "MasterAura", 0x498: "NoClipping", 0x10500: "HousingSpace"}),
    **typed(is_set, {
        0x218: "TargetedAgainEffect", 0x220: "DebrisProjectileFindNewTarget", 0x228: "DebrisProjectileCenterNearestBuilding",
        0x2E0: "PoisonIncreaseSlowly", 0x2E1: "PoisonAffectAir",
        0x478: "TombStone", 0x484: "Overgrowth", 0x499: "DoesNotAffectOwner"}),
    **typed(flag, {0x27D: "BoostLinkedToPoison", 0x408: "BoostDefenders"}),
    **typed(tile, {0x3E4: "MinRadius", 0x488: "TargetingRadius"}),
    **typed(or_100, {0x2A8: "PreferredTargetDamageMod", 0x2AC: "HeroDamageMultiplier"}),
    0x210: ("TargetedProjectile", gid_of("projectiles")), 0x230: ("DebrisProjectileCenter", gid_of("projectiles")),
    0x3F8: ("GiveSpecialAbility", gid_of("special_abilities")),
    0x2A0: ("PreferredTarget", lambda v: 0 if not v else 2 if v == "Wall" else 1),
    # only an obstacle that is in the way would matter to a battle
    0x280: ("SpawnObstacle", lambda v: int(bool(v) and table("obstacles")[v][0].get("Passable") is not True)),
    # a 0 stays 0 here
    0x2B0: ("GuardianDamageMultiplier", lambda v: 100 if v in (None, "") else num(v)),
    0x3D4: ("DamageTHPercent", lambda v: max(num(v), 0) or 100)}
LEVEL_COUNT = 0xC8
IMMUNITIES = 0x40C
IMMUNITY_BITS = {"ImmunitySiegeMachines": 1, "ImmunityOtherCharacters": 2, "ImmunityTH_CC": 4, "ImmunityStorages": 8,
                 "ImmunityWalls": 0x10, "ImmunityOtherBuildings": 0x20, "ImmunityHeroes": 0x40, "ImmunityTotems": 0x80,
                 "ImmunityGuardians": 0x100}

DUPLICATE_LIFETIME = 0x168
SUMMON = 0x10800        # the number of summoned troops; + 0x10 + 0x10r: troop r's four SUMMON_COLUMNS
FIRST_GROUP = SUMMON + 0x100    # + 4r: troop r's SpawnFirstGroupSize
SUMMON_COLUMNS = (("SummonTroop", gid_of("characters")), ("UnitsToSpawn", num), ("SpawnUpgradeLevel", level_index),
                  ("SpawnDuration", num))
SUMMON_FLAGS = typed(flag, {0x460: "UseNoSpawnDelay", 0x461: "UseNoPushbackSpawnDelay"})


def _per_troop(lv, col, convert):
    """The column's value for each summoned troop; the last one stands for the troops past its end."""
    cells = split_list(lv.get(col)) or ["0"]
    return [convert(cells[min(i, len(cells) - 1)]) for i in range(len(split_list(lv.get("SummonTroop"))))]


def _summons(levels):
    row = {SUMMON: [len(split_list(lv.get("SummonTroop"))) for lv in levels]}
    for i, (col, convert) in enumerate(SUMMON_COLUMNS):
        row.update(spread(SUMMON + 0x10 + 4 * i, [_per_troop(lv, col, convert) for lv in levels], 0x10))
    row.update(spread(FIRST_GROUP, [_per_troop(lv, "SpawnFirstGroupSize", num) for lv in levels], 4))
    return row


def _summoning(levels):
    return any(lv.get("SummonTroop") for lv in levels)


def level_rows():
    """{id: {offset: [value per level]}}; the first level's columns have one value."""
    out = {}
    for gid, levels in entities("spells"):
        row = {**per_level(levels, LEVEL_COLUMNS), **per_level(levels[:1], SCALAR_COLUMNS), LEVEL_COUNT: [len(levels)],
               IMMUNITIES: [sum(bit for col, bit in IMMUNITY_BITS.items() if levels[0].get(col) is True)]}
        if _summoning(levels):
            row.update(_summons(levels))
        elif any(lv.get("DuplicateHousing") for lv in levels):
            row[DUPLICATE_LIFETIME] = [num(lv.get("DuplicateLifetime")) for lv in levels]
        out[gid] = row
    return out


def scalar_rows():
    """{id: {offset: value}} of the summoning spells."""
    return {gid: scalars(levels[0], SUMMON_FLAGS)
            for gid, levels in entities("spells") if _summoning(levels)}
