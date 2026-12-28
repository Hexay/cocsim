//! Turret rotation toward the target within the aim cone, with an idle sweep for animated turrets. Carried children are
//! not moved with it.
use super::ability::{ability_active_with_property, immunity_check};
use super::mem::{Mem, Ptr, R};
use super::mover::atan2deg;
use super::object::{combat_getter, modifier_lookup};
use super::vt::{self, angle_norm};

const TURN: i32 = 360_000;

pub fn turret_slew(c: &mut impl Mem, b: Ptr) -> R<()> {
    let combat = combat_getter(c, b)?;
    if combat == 0 || c.u8(b, 0x176, "bld+0x176 AnimateTurret")? == 0 {
        return Ok(());
    }
    let t = c.ptr(combat, 0x28, "combat+0x28 target")?;
    if t == 0 {
        return idle_sweep(c, b, combat);
    }
    c.write(b + 0x177, 1, 1, "bld+0x177 slewed")?;
    let off = turret_offset(c, b, combat)?;
    let a = c.i32(b, 0x15c, "bld+0x15c turret angle")?;
    if off != 0 {
        let step = turn_speed(c, b)?.wrapping_mul(16);
        c.set_i32(b, 0x15c, a.wrapping_add(if off > 0 { step } else { -step }), "bld+0x15c turret angle")?;
    }
    let mut a = c.i32(b, 0x15c, "bld+0x15c turret angle")?;
    let after = turret_offset(c, b, combat)?;
    if after.wrapping_mul(off) < 0 {
        a = (a / 1000).wrapping_add(after).wrapping_mul(1000);
        c.set_i32(b, 0x15c, a, "bld+0x15c turret angle")?;
    }
    a = wrap(a);
    c.set_i32(b, 0x15c, a, "bld+0x15c turret angle")?;
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let cone = c.i32(data, 0x134, "data+0x134 TargetingConeAngle")?;
    if cone < 1 {
        return Ok(());
    }
    let level = c.ptr(b, 8, "obj+0x8 level")?;
    let side = if c.i32(b, 0x2c, "obj+0x2c team")? != 1 { 0x3bc } else { 0x3c4 };
    let idx = c.i32(level, side, "level+0x3bc / +0x3c4 aim slot")?;
    let aim = c.i32(combat, 0x2b4 + 4 * idx as i64 as u64, "combat+0x2b4 aim angles")?;
    let d = a.wrapping_sub(aim.wrapping_mul(1000));
    // the cone fold differs from wrap_half at both ends: [−180000, 180000)
    let d = if d >= 180_000 { d - TURN } else if d < -180_000 { d + TURN } else { d };
    let d = d.min(cone.wrapping_mul(500)).max(cone.wrapping_mul(-500));
    c.set_i32(b, 0x15c, wrap(d.wrapping_add(aim.wrapping_mul(1000))), "bld+0x15c turret angle")
}

/// No target: unless already slewed (+0x177) or waking, turn toward the side's idle point (list +0x1a8[+0x28]).
fn idle_sweep(c: &mut impl Mem, b: Ptr, combat: Ptr) -> R<()> {
    if c.u8(b, 0x177, "bld+0x177 slewed")? != 0 || c.i32(combat, 0x468, "combat+0x468 wake timer")? != 0 {
        return Ok(());
    }
    let level = c.ptr(b, 8, "obj+0x8 level")?;
    let team = c.i32(b, 0x2c, "obj+0x2c team")?;
    let side = c.ptr(level, 0x68 + 8 * team as i64 as u64, "level+0x68 side")?;
    let idx = c.i32(b, 0x28, "bld+0x28 idle index")?;
    let p = if idx < c.i32(side, 0x1b4, "side+0x1b4 count")? {
        let list = c.ptr(side, 0x1a8, "side+0x1a8 list")?;
        c.ptr(list, 8 * idx as i64 as u64, "side+0x1a8 entry")?
    } else {
        0
    };
    if p == 0 {
        return c.write(b + 0x177, 1, 1, "bld+0x177 slewed");
    }
    let (dx, dy) = (vt::x(c, b)?.wrapping_sub(vt::x(c, p)?), vt::y(c, b)?.wrapping_sub(vt::y(c, p)?));
    let a = c.i32(b, 0x15c, "bld+0x15c turret angle")?;
    let d = wrap_half(atan2deg((dx, dy)).wrapping_mul(1000).wrapping_sub(a));
    if d == 0 {
        return c.write(b + 0x177, 1, 1, "bld+0x177 slewed");
    }
    let step = d.abs().min(turn_speed(c, b)?.wrapping_mul(16));
    let a = a.wrapping_add(if d > 0 { step } else { -step });
    c.set_i32(b, 0x15c, wrap(a), "bld+0x15c turret angle")
}

/// Bearing to the target relative to the turret angle, in [−180, 180).
fn turret_offset(c: &mut impl Mem, b: Ptr, combat: Ptr) -> R<i32> {
    let t = c.ptr(combat, 0x28, "combat+0x28 target")?;
    if t == 0 {
        return Ok(0);
    }
    let (dx, dy) = (vt::x(c, t)?.wrapping_sub(vt::x(c, b)?), vt::y(c, t)?.wrapping_sub(vt::y(c, b)?));
    if dx == 0 && dy == 0 {
        return Ok(0);
    }
    Ok(angle_norm(atan2deg((dx, dy)).wrapping_add(c.i32(b, 0x15c, "bld+0x15c turret angle")? / 1000 * -1)))
}

/// `TurnSpeed`, or the ability override.
pub fn turn_speed(c: &mut impl Mem, b: Ptr) -> R<i32> {
    let mods = modifier_lookup(c, b)?;
    if mods != 0 && immunity_check(c, mods, 0x4c)? {
        return ability_turn_speed(c, mods);
    }
    let data = c.ptr(b, 0x18, "obj+0x18 data")?;
    Ok(c.def_word(data, 0x3cc, "BuildingData+0x3cc TurnSpeed")? as i32)
}

/// Highest turn speed among the active abilities, stopping at the first of a lower level.
fn ability_turn_speed(c: &mut impl Mem, mods: Ptr) -> R<i32> {
    let (mut best, mut tier) = (0, i32::MIN);
    for ab in c.ptr_list(mods, 0x18, 0x24, "abilities+0x18 list")? {
        if !ability_active_with_property(c, ab, 0x4c)? {
            continue;
        }
        let lv = c.ptr(ab, 0x10, "ability+0x10 level data")?;
        let t = c.i32(lv, 0x74, "ability level data+0x74")?;
        if tier != i32::MIN && t < tier {
            return Ok(best);
        }
        tier = tier.max(t);
        let data = c.ptr(ab, 0x18, "ability+0x18 data")?;
        best = best.max(c.i32(data, 0x3c8, "ability data+0x3c8 TurnSpeed")?);
    }
    Ok(best)
}

/// (−180000, 180000] as the idle sweep folds a difference.
fn wrap_half(d: i32) -> i32 {
    if d > 180_000 { d - TURN } else if d <= -180_000 { d + TURN } else { d }
}

fn wrap(a: i32) -> i32 {
    if a >= TURN { a - TURN } else if a < 0 { a + TURN } else { a }
}
