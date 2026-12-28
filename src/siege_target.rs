//! When a re-planned path is blocked by a wall, the unit takes the wall as its target, and a wall in reach pauses the
//! walk.
use super::mem::{Ptr, R};
use super::object::movement_getter;
use super::range::in_range;
use super::step::{GOAL, LOCK, StepCalls, TARGET, set_ptr, set_target};
use super::target_tests::is_wall;
use super::valid::valid;

/// globals +0x311 REMEMBER_ORIGINAL_TARGET, +0xd8 SELECTED_WALL_TIME.
const G_REMEMBER: u64 = 0x311;
const G_SELECTED_WALL_TIME: u64 = 0xd8;

pub fn siege_target(c: &mut impl StepCalls, combat: Ptr, wall: Ptr) -> R<()> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    if c.u8(data, 0x1a0, "data+0x1a0 debris troop")? != 0 {
        let old = c.ptr(combat, TARGET, "combat+0x28 target")?;
        return c.find_target_call(combat, 0, old, true);
    }
    let mov = movement_getter(c, owner)?;
    if c.ptr(mov, 0x170, "mov+0x170 order class")? != 0 {
        return set_target::set_target(c, combat, wall, 0);
    }
    let old = c.ptr(combat, TARGET, "combat+0x28 target")?;
    if old != 0 && in_range(c, combat, old, 100)? {
        return Ok(());
    }
    if !valid(c, combat, wall)? {
        set_ptr(c, combat, TARGET, 0, "target")?;
        return c.set_i32(combat, LOCK, 2500, "combat+0x1a8 pick lock");
    }
    if c.global_u8(G_REMEMBER)? != 0 && c.ptr(combat, GOAL, "combat+0x78 goal")? == 0 {
        set_ptr(c, combat, GOAL, old, "goal")?;
    }
    set_ptr(c, combat, TARGET, wall, "target")?;
    if c.get_type(wall)? == 0 {
        select_wall(c, wall)?;
    }
    let mov = movement_getter(c, owner)?;
    // "NoWaitBeforeMovingWhenPathBlockedByReachableWall" ([[level+0x58]+0x28]+0x140 map) is absent: the walk pauses
    if mov != 0 && in_range(c, combat, wall, 100)? {
        c.set_i32(mov, 0x110, 0x40, "mov+0x110 pause")?;
    }
    Ok(())
}

/// A wall routed through stays selected for SELECTED_WALL_TIME. The first selection changes its tile's path cost.
fn select_wall(c: &mut impl StepCalls, b: Ptr) -> R<()> {
    let time = c.global_i32(G_SELECTED_WALL_TIME)?;
    if time >= 1 && is_wall(c, b)? {
        let first = c.i32(b, 0x160, "wall+0x160 selected ms")? == 0;
        c.set_i32(b, 0x160, time, "wall+0x160 selected ms")?;
        if first {
            c.reprice_wall(b)?;
            c.forget_paths();
        }
    }
    Ok(())
}
