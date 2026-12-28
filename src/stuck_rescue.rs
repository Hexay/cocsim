//! Rescue for a unit stuck on a non-passable subtile with no path out: it can clip through obstacles until it reaches
//! passable ground.
use super::char_state::no_clip;
use super::mem::{Mem, Ptr, R};
use super::object::hp_0_test;
use super::step::active;

/// Logic ticks a stuck unit counts before the rescue.
const STUCK_TICKS: i32 = 14;

/// The gate both sites end in: the global, then a living character (vt+0xa0 = 1) past its spawn waits (vt+0x118).
fn rescuable(c: &mut impl Mem, owner: Ptr) -> R<bool> {
    Ok(c.global_u8(0x5ab)? != 0 && c.get_type(owner)? == 1 && hp_0_test(c, owner)? && active(c, owner)?)
}

/// Walking: not flying (+0x199), underground (+0x198) or no-clip (+0x19a), and no leap left (+0x5c).
fn walking(c: &mut impl Mem, mov: Ptr, pm: Ptr) -> R<bool> {
    Ok(c.u8(pm, 0x199, "mov+0x199 flying")? == 0 && c.u8(pm, 0x198, "mov+0x198 underground")? == 0
        && c.u8(pm, 0x19a, "mov+0x19a no-clip")? == 0 && c.i32(mov, 0x5c, "mov+0x5c leap remaining")? < 1)
}

fn pushed(c: &mut impl Mem, mov: Ptr) -> R<bool> {
    Ok(c.i32(mov, 0x128, "mov+0x128 push ms")? >= 1 || c.i32(mov, 0x12c, "mov+0x12c push magnitude")? >= 1)
}

/// Counts the movement ticks of a blocked unit at its path end and eventually rescues it.
pub fn stuck_count(c: &mut impl Mem, mov: Ptr) -> R<()> {
    let pm = c.ptr(mov, 0x18, "mov+0x18 P owner")?;
    if pm != 0 && c.u8(pm, 0x19c, "mov+0x19c on blocked")? != 0
        && c.i32(mov, 0xa8, "mov+0xa8 path left")? <= c.i32(mov, 0xb8, "mov+0xb8 progress")?
        && walking(c, mov, pm)? && (!pushed(c, mov)? || c.u8(mov, 0x130, "mov+0x130")? == 0) {
        let owner = c.ptr(pm, 8, "mov+0x8 owner")?;
        if rescuable(c, owner)? {
            let n = c.i32(mov, 0x134, "mov+0x134 stuck counter")?;
            if n < STUCK_TICKS {
                return c.set_i32(mov, 0x134, n + 1, "mov+0x134 stuck counter");
            }
            c.set_i32(mov, 0x134, 0, "mov+0x134 stuck counter")?;
            return no_clip(c, owner, 2);
        }
    }
    c.set_i32(mov, 0x134, 0, "mov+0x134 stuck counter")
}

/// Used when a search finds no path out of a non-passable start subtile.
pub fn path_rescue(c: &mut impl Mem, mov: Ptr, pm: Ptr) -> R<()> {
    if !walking(c, mov, pm)? {
        return Ok(());
    }
    let held = c.u8(pm, 0x19c, "mov+0x19c on blocked")? != 0 && c.u8(mov, 0x130, "mov+0x130")? == 0;
    if pushed(c, mov)? && !held {
        return Ok(());
    }
    let owner = c.ptr(pm, 8, "mov+0x8 owner")?;
    if rescuable(c, owner)? { no_clip(c, owner, 2) } else { Ok(()) }
}
