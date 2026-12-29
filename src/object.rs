//! Small getters for game objects and their components.
use super::layout::{Hitpoint, Object};
use super::mem::{Mem, Ptr, R};

pub fn hitpoint_getter(m: &mut impl Mem, obj: Ptr) -> R<Ptr> {
    m.component(obj, 0x48, 0x34, 0x4, "obj+0x48 hitpoint")
}

pub fn movement_getter(m: &mut impl Mem, obj: Ptr) -> R<Ptr> {
    m.component(obj, 0x58, 0x34, 0x10, "obj+0x58 movement")
}

pub fn combat_getter(m: &mut impl Mem, obj: Ptr) -> R<Ptr> {
    m.component(obj, 0x40, 0x34, 0x2, "obj+0x40 combat")
}

pub fn modifier_lookup(m: &mut impl Mem, obj: Ptr) -> R<Ptr> {
    m.component(obj, 0xd0, 0x36, 0x8, "obj+0xd0 ability component")
}

/// An object without hitpoints counts as alive.
pub fn hp_0_test(m: &mut impl Mem, obj: Ptr) -> R<bool> {
    if let Some(alive) = alive(m, obj) {
        return Ok(alive);
    }
    let hp = hitpoint_getter(m, obj)?;
    Ok(hp == 0 || m.i32(hp, 0x20, "hitpoint+0x20 hp")? > 0)
}

/// `hp_0_test` from whole objects; None: one is not at hand.
#[inline]
pub fn alive(m: &impl Mem, obj: Ptr) -> Option<bool> {
    let hp = m.view::<Object>(obj)?.hitpoint()?;
    Some(hp == 0 || m.view::<Hitpoint>(hp)?.hp() > 0)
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
