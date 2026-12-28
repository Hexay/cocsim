//! Small getters for game objects and their components.
use super::mem::{Mem, Ptr, R};

pub fn hitpoint_getter(m: &mut impl Mem, obj: Ptr) -> R<Ptr> {
    component(m, obj, 0x48, 0x4, "obj+0x48 hitpoint")
}

pub fn movement_getter(m: &mut impl Mem, obj: Ptr) -> R<Ptr> {
    component(m, obj, 0x58, 0x10, "obj+0x58 movement")
}

pub fn combat_getter(m: &mut impl Mem, obj: Ptr) -> R<Ptr> {
    component(m, obj, 0x40, 0x2, "obj+0x40 combat")
}

pub fn modifier_lookup(m: &mut impl Mem, obj: Ptr) -> R<Ptr> {
    let p = m.ptr(obj, 0xd0, "obj+0xd0 ability component")?;
    if p == 0 || m.u8(obj, 0x36, "obj+0x36 component bits")? >> 3 & 1 == 0 {
        return Ok(0);
    }
    Ok(p)
}

fn component(m: &mut impl Mem, obj: Ptr, off: u64, mask: u8, what: &str) -> R<Ptr> {
    let p = m.ptr(obj, off, what)?;
    if p == 0 || m.u8(obj, 0x34, "obj+0x34 component bits")? & mask == 0 {
        return Ok(0);
    }
    Ok(p)
}

/// An object without hitpoints counts as alive.
pub fn hp_0_test(m: &mut impl Mem, obj: Ptr) -> R<bool> {
    let hp = m.ptr(obj, 0x48, "obj+0x48 hitpoint")?;
    if hp == 0 || m.u8(obj, 0x34, "obj+0x34 component bits")? >> 2 & 1 == 0 {
        return Ok(true);
    }
    Ok(m.i32(hp, 0x20, "hitpoint+0x20 hp")? > 0)
}

/// A unit can move when its base speed is above 0.
pub fn can_move(m: &mut impl Mem, combat: Ptr) -> R<bool> {
    let owner = m.ptr(combat, 8, "combat+0x8 owner")?;
    let mov = movement_getter(m, owner)?;
    if mov == 0 {
        return Ok(false);
    }
    Ok(m.i32(mov, 0xa0, "mov+0xa0 base speed")? > 0)
}
