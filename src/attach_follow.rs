//! How a pet attached to its master follows and faces (Angry Jelly).
use super::ability::immunity_check;
use super::mem::{Mem, Ptr, R, missing};
use super::mover::{MoveCalls, atan2deg, set_position};
use super::object::{combat_getter, hp_0_test, modifier_lookup, movement_getter};
use crate::client_trig::sin1024;

/// Radius of the follow circle round the master (1/512 tile).
const ATTACH_R: i64 = 0x180;

fn pos(m: &mut impl Mem, obj: Ptr) -> R<(i32, i32)> {
    Ok((m.i32(obj, 0x20, "obj+0x20 x")?, m.i32(obj, 0x24, "obj+0x24 y")?))
}

fn bearing(from: (i32, i32), to: (i32, i32)) -> i32 {
    atan2deg((to.0.wrapping_sub(from.0), to.1.wrapping_sub(from.1)))
}

/// The walk heading. An attached pet instead faces its target while engaged, else its master.
pub fn character_heading(m: &mut impl Mem, ch: Ptr) -> R<i32> {
    let mods = modifier_lookup(m, ch)?;
    if mods == 0 || !immunity_check(m, mods, 0x3d)? {
        let mov = movement_getter(m, ch)?;
        return if mov == 0 { Ok(0) } else { m.i32(mov, 0x6c, "mov+0x6c heading") };
    }
    let combat = combat_getter(m, ch)?;
    if combat == 0 {
        return Ok(0);
    }
    let master = m.ptr(combat, 0x498, "combat+0x498 master")?;
    if master == 0 {
        return Ok(0);
    }
    let here = pos(m, ch)?;
    let engaged = m.u8(combat, 0x280, "combat+0x280 attacking")? != 0 || m.i32(combat, 0x140, "combat+0x140")? > 0;
    if engaged && m.i32(combat, 0x478, "combat+0x478 activation delay")? < 1 {
        let t = m.ptr(combat, 0x28, "combat+0x28 target")?;
        if t != 0 {
            return Ok(bearing(here, pos(m, t)?));
        }
    }
    Ok(bearing(here, pos(m, master)?))
}

/// The pet circles behind its master, turning at most 2 degrees per step, on a ring of radius 384.
pub fn attach_follow(c: &mut impl MoveCalls, ab: Ptr) -> R<()> {
    let pet = c.ptr(ab, 0x38, "ability+0x38 owner")?;
    let combat = combat_getter(c, pet)?;
    if combat == 0 {
        return missing("ability speed change on a combatless pet");
    }
    let master = c.ptr(combat, 0x498, "combat+0x498 master")?;
    if master == 0 || !hp_0_test(c, master)? {
        return Ok(());
    }
    let at = pos(c, master)?;
    let mut a = bearing(pos(c, pet)?, at);
    let mut h = character_heading(c, master)?;
    // the turn takes the short way round: the lower of the two is lifted by 360 when they are over 180° apart
    if h.wrapping_sub(a).unsigned_abs() > 180 {
        if a < h { a += 360 } else { h += 360 }
    }
    let deg = (a + h.wrapping_sub(a).clamp(-2, 2)) % 360;
    let cx = (sin1024((deg + 90) as u32) * ATTACH_R / 1024) as i32;
    let cy = (sin1024(deg as u32) * ATTACH_R / 1024) as i32;
    let mov = movement_getter(c, pet)?;
    if mov == 0 {
        return missing("ability speed change on a pet without movement");
    }
    set_position(c, mov, at.0.wrapping_sub(cx), at.1.wrapping_sub(cy))
}
