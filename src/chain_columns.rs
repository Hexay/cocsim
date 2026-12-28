//! The chain attack values of a combat, taken from active abilities instead of the unit data when present.
use super::ability::{chain_flag_override, chain_override, immunity_check, slow_overrides, stun_override};
use super::mem::{Mem, Ptr, R};
use super::object::modifier_lookup;

/// The owner's ability component when an ability with property 0x24 is active.
pub(super) fn chain_mods(c: &mut impl Mem, combat: Ptr) -> R<Option<Ptr>> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let mods = modifier_lookup(c, owner)?;
    Ok((mods != 0 && immunity_check(c, mods, 0x24)?).then_some(mods))
}

/// Chain column `off` of the combat's data, or the abilities' (`ab_off`) under property 0x24.
pub(super) fn column(c: &mut impl Mem, combat: Ptr, off: u64, ab_off: u64, what: &str) -> R<i32> {
    match chain_mods(c, combat)? {
        Some(mods) => chain_override(c, mods, ab_off),
        None => {
            let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
            c.i32(data, off, what)
        }
    }
}

pub fn chain_distance(c: &mut impl Mem, combat: Ptr) -> R<i32> {
    column(c, combat, 0x1ec, 0x18c, "data+0x1ec ChainAttackDistance")
}

/// Only an ability can turn this on.
pub fn keeps_original(c: &mut impl Mem, combat: Ptr) -> R<bool> {
    match chain_mods(c, combat)? {
        Some(mods) => chain_flag_override(c, mods, 0x1a0),
        None => Ok(false),
    }
}

pub(super) fn allows_multiple(c: &mut impl Mem, combat: Ptr) -> R<bool> {
    match chain_mods(c, combat)? {
        Some(mods) => chain_flag_override(c, mods, 0x1a1),
        None => {
            let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
            Ok(c.u8(data, 0x260, "data+0x260 ChainAttackAllowMultipleChains")? != 0)
        }
    }
}

/// Returns stun time, slow time and slow strength.
pub(super) fn status_values(c: &mut impl Mem, combat: Ptr) -> R<(i32, i32, i32)> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let mods = modifier_lookup(c, owner)?;
    let stun = if mods != 0 && immunity_check(c, mods, 0x3f)? { stun_override(c, mods)? } else { 0 };
    if mods != 0 && immunity_check(c, mods, 0xc)? {
        let (t, p) = slow_overrides(c, mods)?;
        return Ok((stun, t, p));
    }
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    Ok((stun, c.i32(data, 0x234, "data+0x234 slow time")?, c.i32(data, 0x238, "data+0x238 slow percent")?))
}

/// The chain's frost or stun flag, set only by an ability.
pub(super) fn status_flag(c: &mut impl Mem, combat: Ptr) -> R<bool> {
    match chain_mods(c, combat)? {
        Some(mods) => chain_flag_override(c, mods, 0x188),
        None => Ok(false),
    }
}
