//! Chooses where a unit should move to attack its target. The ground position search is supplied by the caller.
use super::fire_aim::set_length;
use super::mem::{Mem, Ptr, R};
use super::object::{combat_getter, movement_getter};
use super::pierce_victim::stateless_hash;
use super::range::in_range;
use super::vt::{x, y};
use crate::client_trig::sin1024;

const ORDER: u64 = 0x178;
const GOAL: u64 = 0x138;
const SCRATCH: u64 = 0x148;

fn set_goal(c: &mut impl Mem, mov: Ptr, g: (i32, i32)) -> R<()> {
    c.set_i32(mov, GOAL, g.0, "mov+0x138 goal")?;
    c.set_i32(mov, GOAL + 4, g.1, "mov+0x13c goal")
}

fn set_scratch(c: &mut impl Mem, mov: Ptr, v: (i32, i32)) -> R<()> {
    c.set_i32(mov, SCRATCH, v.0, "mov+0x148")?;
    c.set_i32(mov, SCRATCH + 4, v.1, "mov+0x14c")
}

/// Returns None when the ground position search has to decide.
pub fn goal(c: &mut impl Mem, mov: Ptr, t: Ptr, r: i32) -> R<Option<bool>> {
    let owner = c.ptr(mov, 8, "mov+0x8 owner")?;
    let order = c.ptr(mov, ORDER, "mov+0x178 explicit order")?;
    let combat = combat_getter(c, owner)?;
    if order == 0 && in_range(c, combat, t, 100)? {
        let p = (x(c, owner)?, y(c, owner)?);
        set_goal(c, mov, p)?;
        return Ok(Some(true));
    }
    if c.u8(mov, 0x199, "mov+0x199 flying")? == 0 {
        if order != t {
            return Ok(None);
        }
        let p = (x(c, t)?, y(c, t)?);
        set_goal(c, mov, p)?;
        return Ok(Some(true));
    }
    flyer(c, mov, owner, t, r)?;
    Ok(Some(true))
}

/// A flyer's goal lies at attack reach around the target, at a seeded angle for buildings.
fn flyer(c: &mut impl Mem, mov: Ptr, owner: Ptr, t: Ptr, r: i32) -> R<()> {
    let (tx, ty) = (x(c, t)?, y(c, t)?);
    let combat = combat_getter(c, owner)?;
    let avoid = c.u8(mov, 0x1a2, "mov+0x1a2 AvoidNoise")? != 0;
    let master = if combat != 0 { c.ptr(combat, 0x498, "combat+0x498 master")? } else { 0 };
    let v = if !avoid && movement_getter(c, t)? == 0 && master == 0 {
        let cap = c.global_i32(0x604)?;
        let rr = if cap < 1 || r <= cap { r } else { cap };
        let a = (stateless_hash(c, owner, 0x1d)? as i32 % 360) as u32;
        // C division by 1024 (truncating)
        let s = (sin1024(a) as i32).wrapping_mul(rr) / 1024;
        let co = (sin1024(a + 90) as i32).wrapping_mul(rr) / 1024;
        set_scratch(c, mov, (s, co))?;
        (s, co)
    } else {
        let to = if !avoid && movement_getter(c, t)? == 0 { master } else { owner };
        let d = (x(c, to)?.wrapping_sub(tx), y(c, to)?.wrapping_sub(ty));
        set_scratch(c, mov, d)?;
        let v = set_length(d, r);
        set_scratch(c, mov, v)?;
        v
    };
    let mut g = (v.0.wrapping_add(tx), v.1.wrapping_add(ty));
    set_goal(c, mov, g)?;
    let level = c.ptr(owner, 8, "obj+0x8 level")?;
    let (w, h) = (c.i32(level, 0x18, "level+0x18 map width")?, c.i32(level, 0x1c, "level+0x1c map height")?);
    let (ox, oy) = (x(c, owner)?, y(c, owner)?);
    if !((0..w).contains(&ox) && (0..h).contains(&oy)) {
        return Ok(());
    }
    let clamp = |v: i32, n: i32| if v < 0 { 0x40 } else if v < n { v } else { n.wrapping_sub(0x40) };
    g = (clamp(g.0, w), clamp(g.1, h));
    set_goal(c, mov, g)
}
