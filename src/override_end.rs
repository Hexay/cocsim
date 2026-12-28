//! Ends an override walk: the unit stops and takes the override cooldown, as do carried units that fly or stand on open
//! ground.
use super::forced_drop::forced_drop;
use super::mem::{Ptr, R, missing};
use super::mover::{MoveCalls, clear_path};
use super::object::{combat_getter, movement_getter};
use super::vt;

/// globals +0x6fc MOVEMENT_OVERRIDE_COOLDOWN_MS.
const G_OVERRIDE_COOLDOWN: u64 = 0x6fc;

pub fn override_end(c: &mut impl MoveCalls, combat: Ptr, forced: Ptr, wait: i32) -> R<()> {
    if c.ptr(combat, 0x4c0, "combat+0x4c0")? != 0 {
        c.write(combat + 0x4c0, 8, 0, "combat+0x4c0")?;
    }
    if c.u8(combat, 0x4b8, "combat+0x4b8 override walk")? != 0 {
        let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
        let mov = movement_getter(c, owner)?;
        clear_path(c, mov)?;
        c.write(mov + 0x1a3, 1, 0, "mov+0x1a3 override walk")?;
        c.write(mov + 0x19b, 1, 0, "mov+0x19b chasing")?;
        c.write(combat + 0x4b8, 1, 0, "combat+0x4b8 override walk")?;
        let g = c.global_i32(G_OVERRIDE_COOLDOWN)?;
        c.set_i32(combat, 0x4bc, (if g < 0 { g + 0x3f } else { g }) >> 6, "combat+0x4bc override cooldown")?;
        for o in c.pets(owner)? {
            let free = vt::flies(c, o)? || {
                let (x, y) = (vt::x(c, o)?, vt::y(c, o)?);
                c.passable(mov, x >> 8, y >> 8)?
            };
            if free {
                let oc = combat_getter(c, o)?;
                override_end(c, oc, 0, wait)?;
            }
        }
    }
    if c.ptr(combat, 0x4b0, "combat+0x4b0 forced")? != forced {
        c.write(combat + 0x4b0, 8, forced, "combat+0x4b0 forced")?;
        forced_drop(c, combat, wait, false, false)?;
        if forced != 0 {
            return missing("unsupported new forced target (+0x10 vt+0x1c0)");
        }
    }
    Ok(())
}
