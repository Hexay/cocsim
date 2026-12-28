//! Arrivals that do not end a piercing shot: a returning shot at its far end and a tracking shot passing its target.
use super::fire_aim::set_length;
use super::mem::{Ptr, R};
use super::pierce_victim::{PUSH, pair, set_pair};
use super::projectile_land::{ProjCalls, TARGET};
use super::vt::{x, y};

/// At the far end a returning shot heads back to the launch point and may hit everything again. Returns true when the
/// arrival ends there.
pub(super) fn turn_back(c: &mut impl ProjCalls, p: Ptr) -> R<bool> {
    let launch = pair(c, p, 0x224, "proj+0x224 launch")?;
    let home = (launch.0.wrapping_mul(8), launch.1.wrapping_mul(8));
    if home != pair(c, p, 0x170, "proj+0x170 aim")? {
        set_pair(c, p, 0x170, home, "proj+0x170 aim (return)")?;
        let list = c.ptr(p, 0x290, "proj+0x290 hit-once list")?;
        if list != 0 {
            c.set_i32(list, 0xc, 0, "hit-once list count (return)")?;
        }
        return Ok(true);
    }
    let src = c.ptr(p, 0x158, "proj+0x158 source")?;
    if src != 0 && c.get_type(src)? == 0 {
        c.write(src + 0x176, 1, 1, "building+0x176")?;
    }
    Ok(false)
}

/// A tracking piercing shot keeps flying along the line from shooter to target, and drops the target.
pub(super) fn fly_through(c: &mut impl ProjCalls, p: Ptr) -> R<()> {
    let t = c.ptr(p, TARGET, "proj+0x168 target")?;
    let s = c.ptr(p, 0x158, "proj+0x158 source")?;
    let d = (x(c, t)?.wrapping_sub(x(c, s)?), y(c, t)?.wrapping_sub(y(c, s)?));
    let len = c.i32(p, 0x23c, "proj+0x23c length")?;
    let v = set_length(d, len);
    set_pair(c, p, PUSH, v, "proj+0x178 vector")?;
    let pos = pair(c, p, 0x24c, "proj+0x24c position")?;
    let aim = (v.0.wrapping_mul(8).wrapping_add(pos.0) & !7, v.1.wrapping_mul(8).wrapping_add(pos.1) & !7);
    set_pair(c, p, 0x170, aim, "proj+0x170 aim (through)")
}
