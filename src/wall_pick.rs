//! The Wall Breaker's wall choice: a wall on the way to a nearby building, else the nearest wall with 2 to 7
//! neighbouring walls.
use super::astar::AstarCalls;
use super::gather_key::len2;
use super::home_walk::HomeCalls;
use super::mem::{Ptr, R};
use super::object::{combat_getter, hitpoint_getter, hp_0_test, movement_getter};
use super::path_plan::PlanCalls;
use super::replan::movement_plan;
use super::target_tests::{disabled, is_wall};
use super::vt::{data_type, x, y};

/// globals +0xe4 WALL_BREAKER_SMART_CNT_LIMIT, +0xe8 SMART_RADIUS (·512/100), +0xec SMART_RETARGET_LIMIT.
const G_CNT_LIMIT: u64 = 0xe4;
const G_RADIUS: u64 = 0xe8;
const G_RETARGET_LIMIT: u64 = 0xec;
/// The smart pick keeps this many nearest candidates.
const SMART_LIST: usize = 50;

pub trait WallPickCalls: PlanCalls + HomeCalls + AstarCalls {}
impl<T: PlanCalls + HomeCalls + AstarCalls> WallPickCalls for T {}

/// Also stores the offset from the owner to `obj` as the aim.
fn centre_d2(c: &mut impl WallPickCalls, combat: Ptr, owner: Ptr, obj: Ptr) -> R<i32> {
    let dx = x(c, obj)?.wrapping_sub(x(c, owner)?);
    c.set_i32(combat, 0xa8, dx, "combat+0xa8 offset x")?;
    let dy = y(c, obj)?.wrapping_sub(y(c, owner)?);
    c.set_i32(combat, 0xac, dy, "combat+0xac offset y")?;
    Ok(len2(dx, dy))
}

pub fn wall_pick(c: &mut impl WallPickCalls, combat: Ptr) -> R<Ptr> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let hp = hitpoint_getter(c, owner)?;
    if c.i32(hp, 0x14, "hp+0x14 team")? == 1 {
        return Ok(0);
    }
    let list = c.side_buildings(owner)?;
    let smart = smart_wall(c, combat, owner, &list)?;
    if smart != 0 {
        return Ok(smart);
    }
    let (mut best, mut pick) = (0, 0);
    for &obj in &list {
        if !is_wall(c, obj)? || !hp_0_test(c, obj)? {
            continue;
        }
        let d = centre_d2(c, combat, owner, obj)?;
        if (d < best || pick == 0) && in_wall_line(c, obj)? {
            (best, pick) = (d, obj);
        }
    }
    Ok(pick)
}

/// Whether 2 to 7 of the wall's 8 neighbouring tiles are walls, counting fallen ones.
pub fn in_wall_line(c: &mut impl AstarCalls, wall: Ptr) -> R<bool> {
    let (tx, ty) = (c.i32(wall, 0x20, "obj+0x20 x")? >> 9, c.i32(wall, 0x24, "obj+0x24 y")? >> 9);
    let (w, h) = c.map_size()?;
    let mut n = 0;
    for (dx, dy) in [(-1, -1), (-1, 0), (-1, 1), (0, -1), (0, 1), (1, -1), (1, 0), (1, 1)] {
        let (x, y) = (tx + dx, ty + dy);
        if w <= x || (x | y) < 0 || y >= h {
            continue;
        }
        // All four subtiles blocked.
        if c.tile(x, y)?.mask & 0xf == 0xf {
            n += 1;
            continue;
        }
        for o in c.tile_objects(x, y)? {
            n += is_wall(c, o)? as i32;
        }
    }
    Ok((n as u32).wrapping_sub(2) < 6)
}

/// The first wall on the path to one of the nearest buildings within `SMART_RADIUS`, or 0.
fn smart_wall(c: &mut impl WallPickCalls, combat: Ptr, owner: Ptr, list: &[Ptr]) -> R<Ptr> {
    let limit = c.global_i32(G_CNT_LIMIT)?;
    if limit == 0 {
        return Ok(0);
    }
    let mov = movement_getter(c, owner)?;
    if mov == 0 || c.i32(combat, 0x240, "combat+0x240 retargets")? >= c.global_i32(G_RETARGET_LIMIT)? {
        return Ok(0);
    }
    let mut breakers = 0;
    for ch in c.side_characters(owner)? {
        if ch != 0 && wall_preferring(c, ch)? {
            breakers += hp_0_test(c, ch)? as i32;
        }
    }
    if breakers > limit {
        return Ok(0);
    }
    let r = c.global_i32(G_RADIUS)?;
    let mut near: Vec<(i32, usize)> = Vec::new();
    for (i, &obj) in list.iter().enumerate() {
        if is_wall(c, obj)? || disabled(c, obj)? || !hp_0_test(c, obj)? {
            continue;
        }
        let d = centre_d2(c, combat, owner, obj)?;
        if d > r.wrapping_mul(r) || c.get_type(obj)? != 0 {
            continue;
        }
        if near.len() >= SMART_LIST {
            near.truncate(SMART_LIST - 1);
        }
        let at = near.iter().position(|&(e, _)| d < e).unwrap_or(near.len());
        near.insert(at, (d, i));
    }
    for (_, i) in near {
        let b = list[i];
        if c.get_type(b)? != 0 {
            continue;
        }
        movement_plan(c, mov, b)?;
        let w = c.last_wall(mov)?;
        if w != 0 && is_wall(c, w)? {
            return Ok(w);
        }
    }
    Ok(0)
}

/// A live Wall Breaker that still prefers walls.
fn wall_preferring(c: &mut impl WallPickCalls, ch: Ptr) -> R<bool> {
    let cc = combat_getter(c, ch)?;
    if cc == 0 || c.u8(cc, 0x27d, "combat+0x27d wall preference gate")? != 0 {
        return Ok(false);
    }
    let pt = c.ptr(cc, 0x230, "combat+0x230 PreferredTarget")?;
    Ok(pt != 0 && data_type(c, pt)? == 6 && c.u8(pt, 0x71, "PreferredTarget+0x71")? != 0)
}
