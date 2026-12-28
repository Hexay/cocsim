//! Starts an override walk (a forced target or a dash): the unit drops its target and walks to the point, taking the
//! carried units that are not busy with a target of their own.
use super::mem::{Ptr, R, missing};
use super::object::{combat_getter, movement_getter};
use super::override_end::override_end;
use super::path_plan::{PlanCalls, path_walk};
use super::range::reach;
use super::step::{cooldown, is_siege};
use super::target_tests::is_wall;
use super::vt;

/// Returns false when the walk laid no path.
pub fn override_start(c: &mut impl PlanCalls, combat: Ptr, x: i32, y: i32) -> R<bool> {
    if c.ptr(combat, 0x4c0, "combat+0x4c0 override point")? != 0 {
        c.write(combat + 0x4c0, 8, 0, "combat+0x4c0 override point")?;
    }
    c.write(combat + 0x4b0, 8, 0, "combat+0x4b0 forced")?;
    c.write(combat + 0x28, 8, 0, "combat+0x28 target")?;
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    if vt::x(c, owner)? == x && vt::y(c, owner)? == y {
        return Ok(true);
    }
    c.write(combat + 0x4b8, 1, 1, "combat+0x4b8 override walk")?;
    let engaged = c.i32(combat, 0x140, "combat+0x140 cooldown")? > 0 || c.u8(combat, 0x280, "combat+0x280 attacked")? != 0;
    if engaged && c.i32(combat, 0x478, "combat+0x478 activation delay")? < 1 {
        let n = c.i32(combat, 0x24, "combat+0x24 slots")?;
        for k in 0..n.max(0) as u64 {
            let s = combat + 4 * k;
            c.set_i32(s, 0x118, 0, "no +0x118 wind word")?;
            if c.i32(s, 0x168, "combat+0x168 burst")? != 0 {
                let v = cooldown(c, combat)?;
                c.set_i32(s, 0x140, v, "no +0x140 cooldown word")?;
            }
            c.set_i32(s, 0x168, 0, "no +0x168 burst word")?;
        }
        c.write(combat + 0x280, 1, 0, "combat+0x280 attacked")?;
        c.write(combat + 0x281, 1, 0, "combat+0x281 summoning")?;
        c.write(combat + 0xa0, 8, 0, "combat+0xa0")?;
    }
    let mov = movement_getter(c, owner)?;
    path_walk(c, mov, (x, y), true)?;
    if c.i32(mov, 0x9c, "mov+0x9c path count")? == 0 {
        return Ok(false);
    }
    let gate = if c.global_u8(0x89)? != 0 { 10000 } else { 0 };
    if c.i32(mov, 0x160, "mov+0x160 jump spell")? <= gate && c.i32(mov, 0xcc, "mov+0xcc wall count")? > 0 {
        let wall = c.last_wall(mov)?;
        // A jumped wall blocks only siege machines.
        if wall != 0 && is_wall(c, wall)? && (is_siege(c, owner)? || c.i32(wall, 0x120, "wall+0x120 jumped")? < 1) {
            override_end(c, combat, wall, 1)?;
            return missing("override point (+0x4c0, heap) kept for a wall break");
        }
    }
    let pets = c.pets(owner)?;
    for pet in pets {
        if c.u8(combat, 0x4b8, "combat+0x4b8 override walk")? == 0 || pet == 0 {
            continue;
        }
        let pc = combat_getter(c, pet)?;
        if pc == 0 {
            continue;
        }
        let flies = vt::flies(c, pet)?;
        if !flies {
            let (px, py) = (vt::x(c, pet)?, vt::y(c, pet)?);
            if !c.passable(mov, px >> 8, py >> 8)? {
                continue;
            }
        }
        if c.u8(pc, 0x4b8, "combat+0x4b8 override walk")? == 0 {
            let t = c.ptr(pc, 0x28, "combat+0x28 target")?;
            if t != 0 {
                let goal = if c.ptr(pc, 0x78, "combat+0x78 goal")? != 0 { c.ptr(combat, 0x78, "combat+0x78 goal")? } else { t };
                let pm = movement_getter(c, pet)?;
                let r = reach(c, pm, goal)?.wrapping_add(c.i32(pc, 0x32c, "combat+0x32c reach bonus")?);
                if vt::master_d2(c, flies, t, owner)? <= r.wrapping_mul(r) {
                    continue;
                }
            }
            if !flies && !c.passable(mov, x >> 8, y >> 8)? {
                continue;
            }
        }
        override_start(c, pc, x, y)?;
    }
    Ok(true)
}
