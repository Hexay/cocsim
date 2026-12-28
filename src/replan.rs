//! Path re-planning: find a goal near the target, lay a path to it and trim it.
use super::ability::immunity_check;
use super::astar::seg_len;
use super::goal::goal;
use super::mem::{Ptr, R};
use super::price::d2;
use super::range::attack_range;
use super::vt::box_point;
use super::mover::{atan2deg, clear_path};
use super::object::{combat_getter, modifier_lookup, movement_getter};
use super::path_plan::{PlanCalls, pathfinder, plan_head, rehide_arm, straight_path};
use super::range::{in_range, reach};
use super::siege_mover::siege_mover;
use super::step::is_siege;
use super::target_tests::is_wall;
use super::vt;

pub fn replan(c: &mut impl PlanCalls, mov: Ptr) -> R<()> {
    let owner = c.ptr(mov, 8, "mov+0x8 owner")?;
    let combat = combat_getter(c, owner)?;
    let order = c.ptr(mov, 0x178, "mov+0x178 explicit order")?;
    let t = if order != 0 { order } else { c.ptr(combat, 0x28, "combat+0x28 target")? };
    if t == 0 {
        return Ok(());
    }
    if c.global_u8(0x88)? == 0 && c.i32(mov, 0x5c, "mov+0x5c leap remaining")? >= 1 && c.u8(mov, 0x64, "mov+0x64")? != 0 {
        return Ok(());
    }
    if order == 0 && in_range(c, combat, t, 100)? {
        c.write(mov + 0x19b, 1, 1, "mov+0x19b chasing")?;
        c.write(mov + 0x19d, 2, 0, "mov+0x19d follower flags")?;
        let p = (c.i32(mov, 0x70, "mov+0x70 position")?, c.i32(mov, 0x74, "mov+0x74 position")?);
        c.set_i32(mov, 0x138, p.0, "mov+0x138 goal")?;
        c.set_i32(mov, 0x13c, p.1, "mov+0x13c goal")?;
        straight_path(c, mov, p)?;
        let v = (vt::x(c, t)?.wrapping_sub(p.0), vt::y(c, t)?.wrapping_sub(p.1));
        c.set_i32(mov, 0x6c, atan2deg(v), "mov+0x6c heading")?;
        let delay = if movement_getter(c, t)? != 0 { 1 } else { 0 };
        return c.set_i32(mov, 0x150, delay, "mov+0x150 repath delay");
    }
    if c.i32(mov, 0xa0, "mov+0xa0 base speed")? <= 0 {
        return Ok(());
    }
    movement_plan(c, mov, t)?;
    prune(c, mov, combat, t)?;
    let wall = c.last_wall(mov)?;
    if wall == 0 {
        return Ok(());
    }
    let gate = if c.global_u8(0x89)? != 0 { 10000 } else { 0 };
    if c.i32(mov, 0x160, "mov+0x160 jump spell")? > gate || combat == 0 {
        return Ok(());
    }
    // A jumped wall only blocks siege machines and units on a straight order.
    if is_wall(c, wall)? && !is_siege(c, owner)? && c.u8(mov, 0x1a1, "mov+0x1a1 straight order")? == 0
        && c.i32(wall, 0x120, "wall+0x120 jumped")? > 0
    {
        return Ok(());
    }
    c.wall_retarget(combat, wall)?;
    c.set_i32(mov, 0x150, 0, "mov+0x150 repath delay")
}

/// Ends the path at its first passable point already within attack range of the target's box.
fn prune(c: &mut impl PlanCalls, mov: Ptr, combat: Ptr, t: Ptr) -> R<()> {
    if c.global_u8(0x5a7)? == 0 {
        return Ok(());
    }
    let mut r = attack_range(c, combat, Some(0), false)?.wrapping_sub(0x20);
    let order = c.ptr(mov, 0x178, "mov+0x178 explicit order")?;
    // a flyer's explicit order caps it at half the order's width (vt+0x88 tiles · 256)
    if c.u8(mov, 0x199, "mov+0x199 flying")? != 0 && order != 0 {
        r = r.min(vt::width(c, order)?.wrapping_mul(0x100));
    }
    let r = if r > 0x20 { r } else { 0x20 };
    let n = c.i32(mov, 0x9c, "mov+0x9c path count")?;
    for k in (2..=n).rev() {
        let p = c.path_node(mov, k - 1)?;
        if !c.passable(mov, p.0 >> 8, p.1 >> 8)? {
            continue;
        }
        let q = box_point(c, p.0, p.1, t)?;
        c.set_i32(mov, 0x148, q.0, "mov+0x148 scratch")?;
        c.set_i32(mov, 0x14c, q.1, "mov+0x14c scratch")?;
        if d2(q, p) <= r.wrapping_mul(r) {
            return path_cut(c, mov, k - 1);
        }
    }
    Ok(())
}

/// Drops nodes [0, i), restarts the path at the position and, when the global setting asks, trims the wall list by the
/// dropped length.
fn path_cut(c: &mut impl PlanCalls, mov: Ptr, i: i32) -> R<()> {
    let n = c.i32(mov, 0x9c, "mov+0x9c path count")?;
    let old = c.i32(mov, 0xa8, "mov+0xa8 path left")?;
    let nodes = (i..n).map(|k| c.path_node(mov, k)).collect::<R<Vec<_>>>()?;
    let p = (c.i32(mov, 0x70, "mov+0x70 position")?, c.i32(mov, 0x74, "mov+0x74 position")?);
    let first = nodes.last().map_or(0, |&next| seg_len(p, next));
    let total = nodes.windows(2).fold(first, |s, w| s.wrapping_add(seg_len(w[0], w[1])));
    c.lay_path(mov, &nodes)?;
    c.set_i32(mov, 0x9c, nodes.len() as i32, "mov+0x9c path count")?;
    c.set_i32(mov, 0xb8, 0, "mov+0xb8 progress")?;
    c.set_i32(mov, 0xb4, first, "mov+0xb4 segment length")?;
    c.set_i32(mov, 0xa8, total, "mov+0xa8 path left")?;
    c.set_i32(mov, 0xac, p.0, "mov+0xac segment start")?;
    c.set_i32(mov, 0xb0, p.1, "mov+0xb0 segment start")?;
    if c.global_u8(0x5a7)? == 0 {
        return Ok(());
    }
    c.cut_walls(mov, old.wrapping_sub(total))
}

/// Plans a walk to within reach of the target. A moving target is re-planned partway through the walk.
pub fn movement_plan(c: &mut impl PlanCalls, mov: Ptr, t: Ptr) -> R<()> {
    let owner = c.ptr(mov, 8, "mov+0x8 owner")?;
    let mods = modifier_lookup(c, owner)?;
    if mods != 0 && immunity_check(c, mods, 0x3d)? {
        return Ok(());
    }
    let moving = movement_getter(c, t)? != 0;
    plan_head(c, mov, false)?;
    let r = reach(c, mov, t)?;
    let found = match goal(c, mov, t, r)? {
        Some(f) => f,
        None => c.goal_answer(mov, t, r)?,
    };
    if !found {
        c.set_i32(mov, 0x150, 1000, "mov+0x150 repath delay")?;
        clear_path(c, mov)?;
        return c.write(mov + 0x68, 1, 1, "mov+0x68 no goal");
    }
    let goal = (c.i32(mov, 0x138, "mov+0x138 goal")?, c.i32(mov, 0x13c, "mov+0x13c goal")?);
    let free = c.u8(mov, 0x199, "mov+0x199 flying")? != 0 || c.u8(mov, 0x198, "mov+0x198 underground")? != 0
        || c.u8(mov, 0x19a, "mov+0x19a no-clip")? != 0;
    let nodes = if free {
        straight_path(c, mov, goal)?
    } else if c.u8(mov, 0x1a1, "mov+0x1a1 straight order")? != 0 {
        siege_mover(c, mov, goal)?
    } else {
        pathfinder(c, mov, goal)?
    };
    rehide_arm(c, mov, &nodes)?;
    let delay = if moving {
        let left = c.i32(mov, 0xa8, "mov+0xa8 path left")?.wrapping_sub(c.i32(mov, 0xb8, "mov+0xb8 progress")?);
        (left.wrapping_mul(250) / 512).max(1)
    } else {
        0
    };
    c.set_i32(mov, 0x150, delay, "mov+0x150 repath delay")
}
