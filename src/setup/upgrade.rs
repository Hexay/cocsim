//! A building upgrade from the level JSON, and which components it leaves enabled.
use super::building::{T_ARMY_SLOT, T_COMBAT, T_PRODUCTION, T_RESOURCE, T_UNIT_UPGRADE, owner_bit};
use crate::char_ctor::{Born, w8, w64};
use crate::mem::{Mem, Ptr, R};
use serde_json::Value;

/// The upgrade timer. The battle only checks whether it exists.
const UPGRADE: u64 = 0x140;
const KEYS: [&str; 2] = ["const_t", "m_pUpgradeTimerRemainingSeconds"];

pub fn load_timer(c: &mut impl Mem, bld: Ptr, j: &Value) -> R<()> {
    if KEYS.iter().any(|k| !j[k].is_null()) {
        w64(c, bld + UPGRADE, 1)?;
    }
    Ok(())
}

/// Enables components by level: production and unit upgrade unless locked, and combat, army slot and resource unless
/// upgrading. An unbuilt building keeps its defaults.
pub fn level_enables(c: &mut impl Mem, b: &Born, json_lvl: i32) -> R<()> {
    set(c, b, T_COMBAT, true)?;
    if json_lvl < 0 {
        return Ok(());
    }
    let locked = c.u8(b.ch, 0x166, "bld+0x166 locked")? != 0;
    let idle = c.ptr(b.ch, UPGRADE, "bld+0x140 upgrade")? == 0;
    for (ty, on) in [(T_PRODUCTION, true), (T_UNIT_UPGRADE, !locked), (T_ARMY_SLOT, idle), (T_RESOURCE, idle)] {
        set(c, b, ty, on)?;
    }
    Ok(())
}

/// Combat's part of `level_enables`, after combat_init: the overlay serves the attack data of enabled combats only.
pub fn combat_off(c: &mut impl Mem, b: &Born) -> R<()> {
    if c.ptr(b.ch, UPGRADE, "bld+0x140 upgrade")? != 0 {
        set(c, b, T_COMBAT, false)?;
    }
    Ok(())
}

fn set(c: &mut impl Mem, b: &Born, ty: u64, on: bool) -> R<()> {
    if c.ptr(b.ch, 0x38 + 8 * ty, "component slot")? == 0 {
        return Ok(());
    }
    if ty == T_COMBAT {
        w8(c, b.combat + 0x10, on as u8)?;
    }
    owner_bit(c, b.ch, ty, on)
}
