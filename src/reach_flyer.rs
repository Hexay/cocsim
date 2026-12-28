//! Whether a unit can get close enough to attack a character, given map edges for flyers and flyers hovering over
//! blocked buildings for ground units.
use super::mem::{Mem, Ptr, R, missing};
use super::object::movement_getter;
use super::range::reach;
use super::target_tests::is_wall;
use super::vt::{flies, height, inset, width, x, y};

pub trait ReachCalls: Mem {
    /// The first object of a tile whose four subtiles are all blocked, else 0 (also off the map).
    fn blocked_tile_object(&mut self, owner: Ptr, tx: i32, ty: i32) -> R<Ptr>;
}

pub fn reachable(c: &mut impl ReachCalls, mov: Ptr, t: Ptr) -> R<bool> {
    if c.u8(mov, 0x199, "mov+0x199 flying")? != 0 {
        return flyer_reaches(c, mov, t);
    }
    if movement_getter(c, t)? == 0 || !flies(c, t)? {
        return Ok(true);
    }
    let owner = c.ptr(mov, 8, "mov+0x8 owner")?;
    let (px, py) = (c.i32(t, 0x20, "obj+0x20 x")?, c.i32(t, 0x24, "obj+0x24 y")?);
    let o = c.blocked_tile_object(owner, px >> 9, py >> 9)?;
    if o == 0 {
        return Ok(true);
    }
    if c.get_type(o)? == 9 {
        return missing("unsupported type-9 tile object");
    }
    if is_wall(c, o)? {
        return Ok(true);
    }
    let m = reach(c, mov, 0)?.wrapping_add(inset(c, o)? << 8);
    let (x0, y0) = (c.i32(o, 0x20, "obj+0x20 x")?, c.i32(o, 0x24, "obj+0x24 y")?);
    let (w, h) = (width(c, o)?, height(c, o)?);
    let inside = x0.wrapping_add(m) <= px
        && y0.wrapping_add(m) <= py
        && px <= x0.wrapping_sub(m).wrapping_add(w << 9)
        && py <= y0.wrapping_sub(m).wrapping_add(h << 9);
    Ok(!inside)
}

/// Only character targets and an owner on the map are tested: the target must be within reach of its position clamped
/// to the map.
fn flyer_reaches(c: &mut impl ReachCalls, mov: Ptr, t: Ptr) -> R<bool> {
    if movement_getter(c, t)? == 0 {
        return Ok(true);
    }
    let owner = c.ptr(mov, 8, "mov+0x8 owner")?;
    let level = c.ptr(owner, 8, "obj+0x8 level")?;
    let (ox, oy) = (x(c, owner)?, y(c, owner)?);
    let (w, h) = (c.i32(level, 0x18, "level+0x18 map width")?, c.i32(level, 0x1c, "level+0x1c map height")?);
    if !((0..w).contains(&ox) && (0..h).contains(&oy)) {
        return Ok(true);
    }
    let (tx, ty) = (x(c, t)?, y(c, t)?);
    let edge = |v: i32, n: i32| if v < 0 { 0x40 } else if v < n { v } else { n.wrapping_sub(0x40) };
    let (dx, dy) = (edge(tx, w).wrapping_sub(tx), edge(ty, h).wrapping_sub(ty));
    let r = reach(c, mov, t)?;
    Ok(dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) as u32 <= r.wrapping_mul(r) as u32)
}
