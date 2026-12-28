"""The level row of a special ability: the numbers of its columns, and the entities its cells name."""
from cocsim.tables.ability_ids import split_list
from cocsim.tables.ability_props import level_words
from cocsim.tables.common import PATTERNS, at_least_1, hundredths, level_index, minus_1, num, tile


def _truth(v):
    return int(bool(num(v)))


TILE, X100, INT, BOOL, LVL, LVL1, MIN1 = tile, hundredths, num, _truth, minus_1, level_index, at_least_1
# offset -> (column, converter); a BOOL is one byte, the rest are four
WORDS = {
    0x10: ("AttackRange", TILE), 0x14: ("MinAttackRange", TILE), 0x18: ("AttackSpeed", INT),
    0x20: ("Damage", X100), 0x24: ("DamageRadius", TILE), 0x28: ("RecallTroopsRadius", TILE),
    0x2C: ("RecallHealPercent", INT), 0x30: ("RecallSpeedBoost", INT), 0x34: ("RecallSpeedBoostTimeMS", INT),
    0x38: ("RecallHousing", INT), 0x50: ("Pushback", TILE), 0x54: ("CoolDownOverride", INT), 0x58: ("Speed", TILE),
    0x5C: ("StunOnHitTime", INT), 0x60: ("FrostOnHitTime", INT), 0x64: ("FrostOnHitPercent", INT),
    0x68: ("JumpHeightPercentage", INT), 0x6C: ("DieDamage", X100), 0x70: ("DieDamageRadius", TILE),
    0x80: ("DieDamageDelay", INT), 0x84: ("BoostDamagePercentage", INT), 0x88: ("BoostAttackSpeedPercentage", INT),
    0x8C: ("ExtraDamageFlat", X100), 0x90: ("ExtraDamagePercentageAgainstTarget", INT), 0x94: ("SpeedBoost", TILE),
    0x98: ("StunTargetOnActivateTime", INT), 0xB0: ("PoisonOnHitSpellLevel", LVL), 0xB4: ("PoisonOnHitDuration", INT),
    0xC0: ("RageOnHitSpellLevel", LVL), 0xD0: ("HitSpellLevelOverride", LVL), 0xD4: ("HealthOverride", X100),
    0xD8: ("PercentHealthIncrease", INT), 0x160: ("SelfSpellLevel", LVL), 0x164: ("AuraSpellLevel", LVL1),
    0x168: ("CastSpellLevel", LVL1), 0x16C: ("SpellsBoostedByParent", BOOL), 0x16D: ("CastSpellOnDeactivation", BOOL),
    0x178: ("IncreasingDamage", BOOL), 0x17C: ("TargetKilledCooldownTimer", INT), 0x180: ("ProjectileBounces", INT),
    0x184: ("ChainShootingDistance", INT), 0x188: ("ChainAttackFrostOrStunEnabled", BOOL),
    0x18C: ("ChainAttackDistance", TILE), 0x190: ("ChainAttackDepth", INT), 0x194: ("ChainAttackFactor", INT),
    0x198: ("ChainAttackDelay", INT), 0x19C: ("ChainAttackDamageReductionPercent", INT),
    0x1A0: ("ChainAttackKeepOriginalDamageForInitialHit", BOOL), 0x1A1: ("ChainAttackAllowMultipleChains", BOOL),
    0x1B8: ("FightWithGroups", BOOL), 0x200: ("PenetratingExtraRange", INT), 0x204: ("PenetratingRadius", TILE),
    0x208: ("ActAsPenetratingProjectile", BOOL), 0x20C: ("ActAsPenetratingRadius", TILE),
    0x210: ("ActAsPenetratingDamage", X100), 0x214: ("ActAsPenetratingAirTargets", BOOL),
    0x215: ("ActAsPenetratingGroundTargets", BOOL), 0x220: ("ProjectileOnActivationDirection", INT),
    0x224: ("ProjectileOnActivationCopyTarget", BOOL), 0x228: ("ProjectileOnActivationCircleOutDistance", TILE),
    0x22C: ("ProjectileOnActivationCount", INT), 0x230: ("ProjectileOnActivationDifferentTargets", BOOL),
    0x248: ("GivenAbilityLevel", LVL1), 0x24C: ("GiveAbilityToMaster", BOOL), 0x250: ("MovementOverrideDistance", INT),
    0x258: ("GivenAbilityTargetsOwner", BOOL), 0x259: ("AirTargets", BOOL), 0x25A: ("GroundTargets", BOOL),
    0x25B: ("IsJumper", BOOL), 0x25C: ("SmoothJump", BOOL), 0x25D: ("IgnoreObstacles", BOOL),
    0x25E: ("ReflectsDamage", BOOL), 0x260: ("BarrierRadius", TILE), 0x264: ("AbsorbBurstRadiusMin", TILE),
    0x268: ("AbsorbChargeMax", X100), 0x290: ("ReflectedDamage", X100), 0x294: ("ReflectedRange", TILE),
    0x298: ("ReflectCooldownMS", INT), 0x2AC: ("ShieldProtectionPercent", INT),
    0x2B0: ("TrapShieldProtectionPercent", INT), 0x2B4: ("SquadSplashDamageCap", INT),
    0x2B8: ("SquadSharedTargeting", BOOL), 0x2B9: ("IsInvisible", BOOL), 0x2BA: ("DontHealDuringPreactivateDelay", BOOL),
    0x2BC: ("HealOnActivation", INT), 0x2C0: ("HealOnReflect", X100), 0x2D0: ("TroopCount", INT),
    0x2D4: ("TroopLevel", LVL1),
    0x2D8: ("SpawnDelayBetweenHitsMS", INT), 0x2DC: ("SpawnnedTroopsPerHit", INT),
    0x2E0: ("CopySpawnnedTroopLevelFromAvatar", BOOL), 0x2E1: ("GiveAbilityToSpawnedTroop", BOOL),
    0x2E4: ("SpawnnedTroopsChancePercentage", INT), 0x2E8: ("SpawnnedTroopsPerDamage", INT),
    0x2F0: ("SpawnDist", TILE), 0x3A0: ("RetargetAfterHit", BOOL), 0x3A4: ("BurstCount", INT),
    0x3A8: ("BurstDelay", INT), 0x3AC: ("AmmoCount", INT), 0x3B0: ("OverrideUseBattleIdleAnimation", BOOL),
    0x3B4: ("SelfDamagePerHit", X100), 0x3B8: ("Regeneration", X100), 0x3BC: ("RegenerationTimeBetweenHitsMS", MIN1),
    0x3C0: ("ExtraDamageTaken", X100), 0x3C4: ("LootIncreasePercentage", INT), 0x3C8: ("TurnSpeed", INT),
    0x3CC: ("FixedTargeting", BOOL), 0x3CD: ("HideDefender", BOOL), 0x3CE: ("HideBuildingAnimation", BOOL),
    0x3CF: ("AnimateTurret", BOOL), 0x3D0: ("AnimationActionFrame", INT), 0x3D4: ("AmmoClipShowsAmmo", BOOL),
    0x3D5: ("UseRemainingAmmoOnDeath", BOOL), 0x3DC: ("TriggersTraps", BOOL), 0x3E0: ("DamagePermilHp", INT),
    0x3E4: ("AffectOtherTeam", BOOL), 0x3E5: ("CanTargetInvisibleEnemies", BOOL), 0x3E6: ("MultiTargets", BOOL),
    0x3E8: ("NumMultiTargets", MIN1), 0x3EC: ("MultiHitsTarget", BOOL), 0x3F8: ("OverrideDefenderCount", INT),
    0x3FC: ("OverrideDefenderZ", TILE), 0x400: ("LoseHpPerTick", INT), 0x404: ("LoseHpInterval", INT),
    0x408: ("PreferHeroes", BOOL), 0x40C: ("HeroDamageMultiplier", INT),
}
# offset -> (column, {cell: value}), 0 for any other cell
ENUMS = {0x254: ("MovementOverrideTarget", {"TownHall": 1, "MapCenter": 2, "DirectionOfParent": 3}),
         0x2A8: ("ReflectBehavior", {"MovableCharacterDamageOverrides": 1}),
         0x2EC: ("SpawnPattern", PATTERNS)}
# lists, at the offset of the first entry (capacity at +8, count at +0xc)
VECTORS = {0x100: "AbilityEffect", 0x118: "PreActivationDelayEffect", 0x270: "AbsorbHitEffect",
           0x280: "AbsorbChargeEffect", 0x1D0: "ProjectileVariantByTargetMaxHP", 0x1E0: "ProjectileVariantByTargetType"}
# offset -> (column, the tables that may hold the entity it names); the ids of effects are not known
SPELL, PROJ, BCLASS, EFFECT = ("spells",), ("projectiles",), ("building_classes",), ("effect",)
POINTERS = {
    0x40: ("PreferedTargetBuildingClass", BCLASS), 0x48: ("SecondaryTargetBuildingClass", BCLASS),
    0x78: ("DieDamageEffect", EFFECT), 0xA0: ("ExtraDamageTarget", BCLASS), 0xA8: ("PoisonOnHitSpell", SPELL),
    0xB8: ("RageOnHitSpell", SPELL), 0xC8: ("HitSpellOverride", SPELL), 0xF0: ("AttackEffect", EFFECT),
    0xF8: ("HitEffect", EFFECT), 0x110: ("ActivationEffect", EFFECT), 0x128: ("RecallRadiusRingEffect", EFFECT),
    0x130: ("RecallRedeployEffect", EFFECT), 0x138: ("PreDeactivationDelayEffect", EFFECT),
    0x140: ("ActivationCriteriaProgressEffect", EFFECT), 0x148: ("AuraSpell", SPELL), 0x150: ("SelfSpell", SPELL),
    0x158: ("CastSpell", SPELL), 0x170: ("CastSpellTarget", BCLASS), 0x1A8: ("ChainAttackEffect", EFFECT),
    0x1B0: ("PreAttackEffect", EFFECT), 0x1F0: ("ProjectileOnActivation", PROJ),
    0x218: ("ActAsPenetratingHitEffect", EFFECT), 0x238: ("GiveAbilityToCharacter", ("characters", "heroes")),
    0x240: ("GivenAbility", ("special_abilities",)), 0x2A0: ("ReflectProjectile", PROJ),
    0x2C8: ("SpawnedTroop", ("characters", "heroes", "pets")), 0x1F8: ("ProjectileVisOverride", EFFECT),
    0x3F0: ("OverrideDefenderCharacter", EFFECT),
}
PROJECTILES = 0x1C0     # a list too
ROW_LEN = 0x410
# (offset, length) of what is left out: names, what the game draws, the preview
OPAQUE = [(0x0, 0x10), (0x2F8, 0x90), (0x388, 0x10), (0x398, 8)]
# lists of numbers grow by doubling, from 5; the others have exactly their length
GROWN = (0x1D0, 0x1E0)


def _capacity(count, grown):
    if not grown:
        return count
    capacity = 0
    while capacity < count:
        capacity = max(5, 2 * capacity)
    return capacity


def row(levels, level):
    """({offset: (width, value)}, {offset: (tables, cell or None)}, [projectile names], [(offset, length) left out])
    of one level, the last one past the end."""
    lv = levels[min(level, len(levels) - 1)]
    words = {off: (1 if convert is BOOL else 4, convert(lv.get(col))) for off, (col, convert) in WORDS.items()}
    words[0x1C] = (4, int(num(lv.get("AttackSpeed")) * num(lv.get("DPS")) / 10))
    if words[0x2F0][1] == 0:    # SpawnDist
        words[0x2F0] = (4, -1)
    words.update({off: (4, values.get(lv.get(col), 0)) for off, (col, values) in ENUMS.items()})
    words[0xE0], words[0xE8] = ((8, word) for word in level_words(lv))
    references = {off: (tables, lv.get(col) or None) for off, (col, tables) in POINTERS.items()}
    if references[0x150][1] is None:    # SelfSpellLevel without a SelfSpell
        words[0x160] = (4, 0)
    if references[0x1F0][1] is not None and words[0x22C][1] == 0:   # ProjectileOnActivationCount
        words[0x22C] = (4, 1)
    # TODO: some spawned troops lower TroopLevel (0x2d4); not applied
    opaque = list(OPAQUE)
    projectiles = split_list(lv.get("Projectile"))
    counts = {PROJECTILES: len(projectiles), **{off: len(split_list(lv.get(col))) for off, col in VECTORS.items()}}
    for off, count in counts.items():
        words[off + 8] = (4, _capacity(count, off in GROWN))
        words[off + 0xC] = (4, count)
        if count:
            opaque.append((off, 8))
        else:
            words[off] = (8, 0)
    return words, references, projectiles, opaque
