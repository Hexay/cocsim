//! Whether an attacker's target is in range, including the turret's aim cone.
use super::ability::immunity_check;
use super::mem::{Mem, Ptr, R};
use super::object::{combat_getter, modifier_lookup, movement_getter};
use super::range::in_range;
use super::step::is_siege;
use super::target_tests::is_wall;
use super::vt::{angle_norm, x, y};
use crate::client_trig::atan2deg;

/// Buildings with a targeting cone must face the target within half of it, aimed turrets within 5 degrees, others
/// always pass.
pub fn cone_check(m: &mut impl Mem, owner: Ptr, t: Ptr) -> R<bool> {
    let combat = combat_getter(m, owner)?;
    let cone = if combat == 0 {
        0
    } else {
        let data = m.ptr(combat, 0x18, "combat+0x18 data")?;
        m.i32(data, 0x134, "data+0x134 TargetingConeAngle")?
    };
    if cone == 0 {
        let def = m.ptr(owner, 0x18, "obj+0x18 data")?;
        if m.def_word(def, 0x122, "BuildingData+0x122 NeedsAim")? == 0 {
            return Ok(true);
        }
    }
    let (dx, dy) = (x(m, t)?.wrapping_sub(x(m, owner)?), y(m, t)?.wrapping_sub(y(m, owner)?));
    let off = if dx == 0 && dy == 0 {
        0
    } else {
        let facing = m.i32(owner, 0x15c, "building+0x15c turret angle")? / 1000;
        angle_norm((atan2deg(dx, dy) as i32).wrapping_sub(facing))
    };
    Ok(if cone == 0 { off.abs() < 5 } else { off.abs() <= (cone + (cone < 0) as i32) >> 1 })
}

/// Also records the aim. Leaping or spawning characters are never in range.
pub fn attack_in_range(m: &mut impl Mem, combat: Ptr, t: Ptr) -> R<bool> {
    let owner = m.ptr(combat, 8, "combat+0x8 owner")?;
    if !in_range(m, combat, t, 100)? {
        if !is_siege(m, owner)? {
            return Ok(false);
        }
        let mods = modifier_lookup(m, owner)?;
        let data = m.ptr(combat, 0x18, "combat+0x18 data")?;
        if !(mods != 0 && immunity_check(m, mods, 0x30)?) && m.u8(data, 0xdc, "data+0xdc PenetratingProjectile")? == 0 {
            return Ok(false);
        }
    }
    if m.get_type(owner)? == 0 && !cone_check(m, owner, t)? {
        return Ok(false);
    }
    if m.get_type(t)? == 1
        && (m.i32(t, 0x144, "char+0x144 spawn delay")? > 0 || m.i32(t, 0x148, "char+0x148")? > 0)
    {
        return Ok(false);
    }
    if m.u8(combat, 0x293, "combat+0x293 AttackMultipleBuildings")? == 0 || is_wall(m, t)? || m.get_type(t)? != 0 {
        return Ok(true);
    }
    let mov = movement_getter(m, owner)?;
    Ok(mov == 0 || m.i32(mov, 0x18 + 0x84, "mov+0x9c path count")? == 0)
}
