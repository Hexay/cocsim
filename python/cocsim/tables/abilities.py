"""Special ability rows: what starts and ends an ability, and the projectiles it fires."""
from cocsim.tables.ability_ids import split_list
from cocsim.tables.common import entities, flag, gid_of, gids, num, per_level, spread, typed
from cocsim.tables.projectiles import list_columns

LEVEL_COLUMNS = {**typed(num, {
    0xF9: "IsPlaceholder", 0x130: "PreActivationDelayTime", 0x138: "PreDeactivationDelayTime",
    0x140: "DontActivateWhenDead", 0x148: "ActiveAfterTime", 0x150: "ActiveAfterTakingDamage", 0x158: "MaxActivations",
    0x160: "ActiveOnExtraPowerLevel", 0x168: "ActiveAfterPlayerInput", 0x170: "ActiveAfterPlaceCommand",
    0x178: "ActiveAfterNumHits", 0x180: "ActivateAfterNumReceivedHits", 0x188: "ActiveWhileAlive", 0x190: "ActiveOnDeath",
    0x198: "ActivateAfterHomeBuildingDies", 0x1A0: "ActivateAfterTownHallDies", 0x1A8: "ActiveOnMasterDeath",
    0x1B0: "SimulatePlayerInputOnDeath", 0x1B8: "ActivationCanOverrideActiveAbility", 0x1C0: "ActivateFromGameSystem",
    0x1C8: "ActiveAfterBattleBegin", 0x1D0: "ActiveOnAttackBegin", 0x1D8: "ActiveAfterTimeTargeting",
    0x1E0: "ActiveAfterFriendlyHousingSpaceDied", 0x1E8: "ActiveAfterNumBuildingsDestroyed",
    0x1F0: "ActiveOnBecomingTargetable", 0x1F8: "ProximityRadius", 0x200: "ProximityDeactivateRadius",
    0x218: "ActiveOnUnderground", 0x220: "SpawnRemainingTroopsOnDeath", 0x228: "DeactivateWhenAnyCriteriaMet",
    0x230: "DeactivateAfterPlayerInput", 0x238: "BlockActivationWhileActive", 0x240: "TriggerCooldownOnDeactivation",
    0x248: "DeactivateAfterTime", 0x250: "DeactivateAfterTakingDamage", 0x258: "DeactivateAfterNumberOfHits",
    0x260: "DeactivateAfterNumReceivedHits", 0x268: "DeactivateFromGameSystem", 0x270: "DeactivateAfterMasterDies",
    0x278: "DeactivateOnDeath", 0x280: "DeactivateAfterHomeBuildingDies", 0x288: "DeactivateWhenAllSpawnsDone",
    0x290: "DeactivateAfterTimeTargeting", 0x298: "DeactivateAfterTargetingTimeReset",
    0x2A0: "DeactivateAfterNumBuildingsDestroyed", 0x2A8: "DeactivateFromBecomingTargetable",
    0x2B0: "DeactivateAfterHousingSpaceDeployed", 0x2B8: "ActivationCooldown", 0x2C8: "NotPausedWhileRecalled",
    0x2D8: "ForceRetargetOnActivation", 0x2E0: "ForceRetargetOnDeactivation"}),
    0x10808: ("PoisonOnHitSpell", gid_of("spells"))}

TEAMS = {"Ally": 1, "Any": 2}  # else 0: enemies
ALTITUDES = {"AirAndGround": 1, "Air": 2, "Ground": 3, "SameAsSelf": 4}
PROXIMITY_COLUMNS = {
    **typed(flag, {0x208: "ProximityActivateOnAbsence", 0x209: "ProximityDetectsUntargetable",
                   0x20A: "ProximityDetectsInvisible", 0x20B: "ProximityDetectsDashing",
                   0x20C: "ProximityRequiresCanOpenCC", 0x20D: "ProximityIgnoreSquadMembers"}),
    0x210: ("ProximityTeam", lambda v: TEAMS.get(v, 0)), 0x214: ("ProximityAltitude", lambda v: ALTITUDES.get(v, 0))}

PRIORITY = 0x74         # the first level's at every level
EXTRA_ABILITIES = 0xB8  # how many there are
TARGET_TYPES = 0x10500  # + i: entry i of ProjectileVariantByTargetType; + 0xF0: the count
TARGET_TYPE_CODES = {"Troop": 0, "Spell": 1, "Hero": 2, "Siege": 3, "Pet": 4}  # else -1
TARGET_CLASS = 0x10800  # id of the preferred building class, -1 when a single building is preferred
DELAY_EFFECTS = 0x10810  # + i: entry i of PreActivationDelayEffect is set

# on the projectile an ability fires on activation: the ability's preferred class, and its damage to it in percent
SHOT_CLASS, SHOT_PERCENT = 0x10900, 0x10904


def _target_class(lv):
    if lv.get("PreferedTargetBuilding"):
        return -1
    return gids("building_classes").get(lv.get("PreferedTargetBuildingClass"), 0)


def level_rows():
    """{id: {offset: [value per level]}}; the proximity columns hold the first level's value only."""
    out = {}
    for gid, levels in entities("special_abilities"):
        row = list_columns(levels, ("Projectile", "ProjectileOnActivation"))
        types = [[TARGET_TYPE_CODES.get(s, -1) for s in split_list(lv.get("ProjectileVariantByTargetType"))] for lv in levels]
        row[TARGET_TYPES + 0xF0] = [len(t) for t in types]
        row.update(spread(TARGET_TYPES, types))
        row.update(per_level(levels, LEVEL_COLUMNS))
        row.update(per_level(levels[:1], PROXIMITY_COLUMNS))
        row[PRIORITY] = [num(levels[0].get("Priority"))] * len(levels)
        row[EXTRA_ABILITIES] = [len(split_list(lv.get("ExtraAbilities"))) for lv in levels]
        row[TARGET_CLASS] = [_target_class(lv) for lv in levels]
        effects = [[int(e != "null") for e in split_list(lv.get("PreActivationDelayEffect"))] for lv in levels]
        row.update(spread(DELAY_EFFECTS, effects))
        out[gid] = row
    return out


def projectile_rows():
    """{projectile id: {offset: [value]}} of the projectiles abilities fire on activation."""
    out, projectiles = {}, gids("projectiles")
    for _, (first, *_) in entities("special_abilities"):
        target = gids("building_classes").get(first.get("PreferedTargetBuildingClass"), 0)
        extra = num(first.get("ExtraDamagePercentageAgainstTarget"))
        for name in split_list(first.get("ProjectileOnActivation")):
            if target and name in projectiles:
                out[projectiles[name]] = {SHOT_CLASS: [target], SHOT_PERCENT: [100 + extra]}
    return out
