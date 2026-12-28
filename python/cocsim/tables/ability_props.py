"""Which properties an ability level overrides, as the bits of the level row's two words at +0xe0 and +0xe8. A bit is set
when its column is filled in this level's row or an earlier one, even with 0 or FALSE."""

# bit -> column (or either of two)
PROPS = {
    0x00: "AttackRange", 0x01: "MinAttackRange", 0x03: "AttackSpeed", 0x04: ("DPS", "Damage"),
    0x11: "DamageRadius", 0x12: "PreferedTargetBuildingClass", 0x07: "Pushback", 0x02: "CoolDownOverride",
    0x3F: "StunOnHitTime", 0x4E: "StunTargetOnActivateTime", 0x0C: "FrostOnHitTime", 0x0F: "JumpHeightPercentage",
    0x2F: "ExtraDamageFlat", 0x2E: "ExtraDamageTarget", 0x4F: "PoisonOnHitSpell", 0x62: "RageOnHitSpell",
    0x6F: "HitSpellOverride", 0x70: "HitSpellLevelOverride", 0x3E: "HealthOverride",
    0x4A: "PercentHealthIncrease", 0x08: "Speed", 0x37: "SpeedBoost", 0x09: "Projectile",
    0x19: "ReflectProjectile", 0x1A: "ReflectBehavior", 0x2A: "ProjectileOnActivation",
    0x71: "ProjectileVisOverride", 0x30: "PenetratingExtraRange", 0x31: "ActAsPenetratingProjectile",
    0x0A: "AuraSpell", 0x1D: "SelfSpell", 0x1E: "CastSpell", 0x13: "IncreasingDamage",
    0x60: "TargetKilledCooldownTimer", 0x14: "ProjectileBounces", 0x15: "ChainShootingDistance",
    0x24: "ChainAttackDistance", 0x25: "PreAttackEffect", 0x0D: "AttackEffect", 0x10: "HitEffect",
    0x05: "AirTargets", 0x06: "GroundTargets", 0x0B: "IsJumper", 0x0E: "SmoothJump", 0x1C: "IgnoreObstacles",
    0x16: "ReflectsDamage", 0x17: "ReflectedDamage", 0x18: "ReflectedRange", 0x1B: "ReflectCooldownMS",
    0x29: "HealOnReflect", 0x1F: "ShieldProtectionPercent", 0x20: "TrapShieldProtectionPercent",
    0x77: "SquadSplashDamageCap", 0x78: "SquadSharedTargeting", 0x21: "DieDamage", 0x50: "DieDamageRadius",
    0x51: "DieDamageEffect", 0x52: "DieDamageDelay", 0x2C: "BoostDamagePercentage",
    0x2D: "BoostAttackSpeedPercentage", 0x22: "GiveAbilityToCharacter", 0x23: "GiveAbilityToMaster",
    0x26: "FightWithGroups", 0x5E: "MovementOverrideTarget", 0x27: "IsInvisible", 0x28: "HealOnActivation",
    0x2B: "SpawnedTroop", 0x32: "SpawnnedTroopsChancePercentage", 0x33: "SpawnnedTroopsPerDamage",
    0x72: "RecallTroopsRadius", 0x73: "RecallHealPercent", 0x74: "RecallSpeedBoost",
    0x75: "RecallSpeedBoostTimeMS", 0x76: "RecallHousing", 0x35: "Regeneration", 0x36: "ExtraDamageTaken",
    0x4B: "LootIncreasePercentage", 0x38: "SelfDestruct", 0x39: "DisableAttacking",
    0x3A: "SecondaryTargetBuildingClass", 0x3B: "DisableDefaultEquipment", 0x3C: "Untargetable",
    0x3D: "AttachToMaster", 0x40: "DisableRetargeting", 0x5F: "ImmuneToFriendlySpells",
    0x41: "RetargetAfterHit", 0x42: "BurstCount", 0x43: "BurstDelay", 0x79: "AmmoCount",
    0x44: "OverrideExportName", 0x45: "OverrideExportNameBase", 0x56: "OverrideConstructionExportName",
    0x57: "OverrideUpgradeExportName", 0x58: "OverrideLockedExportName", 0x59: "OverrideDamagedExportName",
    0x46: "OverrideTID", 0x5C: "OverrideSWF", 0x48: "OverrideStatBars", 0x47: "OverrideInfoTID",
    0x49: "OverridePreviewScenario", 0x4C: "TurnSpeed", 0x4D: "FixedTargeting", 0x53: "HideDefender",
    0x54: "HideBuildingAnimation", 0x55: "AnimateTurret", 0x7A: "AnimationActionFrame",
    0x7B: "AmmoClipShowsAmmo", 0x7C: "UseRemainingAmmoOnDeath", 0x5A: "OverrideUseBattleIdleAnimation",
    0x5D: "TriggersTraps", 0x5B: "OverrideAOEIndicator", 0x61: "DamagePermilHp", 0x63: "AffectOtherTeam",
    0x64: "CanTargetInvisibleEnemies", 0x65: "MultiTargets", 0x66: "NumMultiTargets", 0x67: "MultiHitsTarget",
    0x68: "OverrideDefenderCharacter", 0x69: "OverrideDefenderCount", 0x6A: "OverrideDefenderZ",
    0x6B: "LoseHpPerTick", 0x6C: "LoseHpInterval", 0x6D: "PreferHeroes", 0x6E: "HeroDamageMultiplier",
}


def _columns(spec):
    return spec if isinstance(spec, tuple) else (spec,)


def level_words(level):
    """[bits 0-63, bits 64-127] of one level row."""
    words = [0, 0]
    for prop, spec in PROPS.items():
        if any(level.get(col) is not None for col in _columns(spec)):
            words[prop >> 6] |= 1 << (prop & 63)
    return words
