//! Whether a combat component may target an object: healers take living team-mates, everyone else takes living enemies
//! it can duel or reach.
use super::mem::{Mem, Ptr, R, missing};
use super::ability::immunity_check;
use super::object::{can_move, combat_getter, hitpoint_getter, hp_0_test, modifier_lookup};

/// Calls `valid` needs from the caller.
pub trait ValidCalls: Mem {
    fn damage_0(&mut self, combat: Ptr) -> R<i32>;
    fn immunity_class(&mut self, obj: Ptr) -> R<u32>; // GameObject vt+0x1f0
    fn duel_able_foe_test(&mut self, combat: Ptr, target: Ptr) -> R<bool>;
    fn enemy_test(&mut self, hitpoint: Ptr, owner: Ptr) -> R<bool>;
    fn in_range(&mut self, combat: Ptr, target: Ptr, percent: i32) -> R<bool>;
    fn scouting(&mut self, x: Ptr) -> R<bool>;
}

/// The data side of the healer test, without the damage term.
pub fn healer_data(m: &mut impl Mem, combat: Ptr) -> R<bool> {
    let data = m.ptr(combat, 0x18, "combat+0x18 data")?;
    Ok(m.i32(data, 0x128, "data+0x128 ShockwavePushStrength")? == 0
        && m.i32(data, 0x138, "data+0x138 Damage2")? <= 0
        && m.u8(data, 0x1a0, "data+0x1a0 ConsumeDebrisOnSummon")? == 0)
}

/// Approximates the unit's damage (×100) without equipment. Terms that could change its sign return Missing instead of
/// a guess.
pub fn damage_0_approx(m: &mut impl Mem, combat: Ptr) -> R<i32> {
    let data = m.ptr(combat, 0x18, "combat+0x18 data")?;
    let damage = m.i32(data, 0x24, "data+0x24 Damage (damage_0 approx)")?;
    let owner = m.ptr(combat, 8, "combat+0x8 owner")?;
    let comp = modifier_lookup(m, owner)?;
    if comp != 0 && immunity_check(m, comp, 4)? {
        return crate::ability::ability_damage(m, comp);
    }
    if damage <= 0 && m.get_type(owner)? == 0 && m.i32(owner, 0x22c, "building+0x22c weapon level")? >= 0 {
        return missing("unsupported building weapon DPS term (data Damage 0)");
    }
    Ok(damage)
}

fn heals(c: &mut impl ValidCalls, combat: Ptr) -> R<bool> {
    Ok(c.damage_0(combat)? <= 0 && healer_data(c, combat)?)
}

pub fn valid(c: &mut impl ValidCalls, combat: Ptr, obj: Ptr) -> R<bool> {
    if obj == 0 {
        return Ok(false);
    }
    // Only healers may take an untargetable or builder target.
    let foe_combat = combat_getter(c, obj)?;
    if foe_combat != 0
        && (c.i32(foe_combat, 0x278, "target combat+0x278 untargetable")? > 0
            || c.ptr(foe_combat, 0x4a0, "target combat+0x4a0 builder hut")? != 0)
        && !heals(c, combat)?
    {
        return Ok(false);
    }
    // `TargetingImmunity` against the target's class, which is computed only when the mask is non-zero.
    let hp = hitpoint_getter(c, obj)?;
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let mask = c.i32(data, 0x26c, "data+0x26c TargetingImmunity")? as u32;
    if mask != 0 && mask & c.immunity_class(obj)? != 0 {
        return Ok(false);
    }
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    if !heals(c, combat)? {
        if c.duel_able_foe_test(combat, obj)? {
            return Ok(true);
        }
        if hp != 0 && c.enemy_test(hp, owner)? {
            return if can_move(c, combat)? { Ok(true) } else { c.in_range(combat, obj, 100) };
        }
        // Dead buildings are targets only for `ConsumeDebrisOnSummon` units, with one exception.
        if hp_0_test(c, obj)? || c.u8(data, 0x1a0, "data+0x1a0 ConsumeDebrisOnSummon")? == 0 || c.get_type(obj)? != 0 {
            return Ok(false);
        }
        return Ok(c.u8(obj, 0x241, "building+0x241")? == 0);
    }
    let builder = c.ptr(combat, 0x4a0, "combat+0x4a0 builder hut")?;
    if hp == 0 {
        if builder == 0 {
            return Ok(false);
        }
        let level = c.ptr(owner, 8, "obj+0x8 level")?;
        let x = c.ptr(level, 0x58, "level+0x58")?;
        return c.scouting(x);
    }
    let at_max = c.i32(hp, 0x20, "hitpoint+0x20 hp")? == c.i32(hp, 0x1c, "hitpoint+0x1c max hp 2")?;
    if builder != 0 && at_max {
        return Ok(false);
    }
    let team = c.i32(hp, 0x14, "hitpoint+0x14 team")?;
    let own_hp = hitpoint_getter(c, owner)?;
    if team != c.i32(own_hp, 0x14, "hitpoint+0x14 team")? {
        return Ok(false);
    }
    if c.u8(data, 0x25d, "data+0x25d OnlyHealDamagedTargets")? != 0 && at_max {
        return Ok(false);
    }
    hp_0_test(c, obj)
}
