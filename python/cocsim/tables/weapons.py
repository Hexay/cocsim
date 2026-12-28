"""Buildings that fight with a weapon: the building level's own attack item, with the weapon's MERGED columns over it."""
from cocsim.content import table
from cocsim.tables.common import entities, gid_of, gids, num, per_level, tile_down, typed
from cocsim.tables.items import item_row

MERGED = ("AttackRange", "AttackSpeed", "CoolDownOverride", "DPS", "Damage", "Projectile", "AttackEffect",
          "AttackEffect2", "HitEffect", "AirTargets", "GroundTargets", "MultiTargets", "MultiHitsTarget",
          "SelfAsAoeCenter", "Pushback", "NumMultiTargets", "CustomTargetHitBuildingInRange", "OnlyHealDamagedTargets",
          "UseHealthToHeal", "UseHealthToHealPercentModifier")
DIE_DAMAGE, DIE_CENTRE = 0x10A00, 0x10A10
DEATH_COLUMNS = {**typed(num, {0x10A04: "DieDamageDelay", DIE_CENTRE: "AttackCenterOnDeath", 0x10A14: "DieDamage"}),
                 0x10A08: ("DieDamageRadius", tile_down), 0x10A0C: ("DieDamageSpell", gid_of("spells"))}


def _merged(level, weapon):
    return {**level, **{col: weapon.get(col) for col in MERGED}}


def armed_levels(levels):
    """A building's level rows with the Weapon each level names."""
    weapons = table("weapons")
    return [_merged(lv, weapons[lv["Weapon"]][0]) if lv.get("Weapon") in weapons else lv for lv in levels]


def death_columns(levels):
    """What each building level's Weapon does when the building falls, 0 without a weapon."""
    return per_level([table("weapons").get(lv.get("Weapon"), [{}])[0] for lv in levels], DEATH_COLUMNS)


def _mode_levels(name, levels):
    """The levels of a weapon mode over those of the building that unlocks it; its own where no building does."""
    owner = next((b for b in table("buildings").values() if any(lv.get("UnlockWeaponMode") == name for lv in b)), None)
    if owner is None:
        return levels
    return [_merged(owner[min(i, len(owner) - 1)], lv) for i, lv in enumerate(levels)]


def level_rows():
    """{id: {offset: [value per level]}}; a building in a weapon mode reads the mode's row instead of its own."""
    names, out = {gid: name for name, gid in gids("weapons").items()}, {}
    for gid, own in entities("weapons"):
        levels = _mode_levels(names[gid], own)
        out[gid] = {**item_row(levels), DIE_DAMAGE: [num(lv.get("DieDamage")) for lv in levels],
                    DIE_CENTRE: [num(lv.get("AttackCenterOnDeath")) for lv in own]}
    return out
