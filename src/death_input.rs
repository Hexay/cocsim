//! Hero abilities fired automatically by a lethal hit, before the victim's hit points drop.
use super::ability::data_has_property;
use super::ability_activate::{activate, gear_heal, lv_i32, lv_u8, prop, set_active};
use super::ability_arrow::ArrowCalls;
use super::ability_deactivate::deactivate;
use super::ability_gates::delay_gate;
use super::ability_update::triggers;
use super::hit::HitCalls;
use super::mem::{Mem, Ptr, R};
use super::object::hp_0_test;
use super::target_tests::is_hero;

fn abilities(c: &mut impl Mem, comp: Ptr) -> R<Vec<Ptr>> {
    c.ptr_list(comp, 0x18, 0x24, "abilities+0x18 list")
}

/// Allows it with the Auto Use Hero Abilities setting on, or for non-heroes outside village 1.
pub(super) fn lethal_gate(c: &mut impl HitCalls, level: Ptr, ch: Ptr) -> R<bool> {
    if !is_hero(c, ch)? && c.i32(level, 0x490, "level+0x490 village")? != 1 {
        return Ok(true);
    }
    c.auto_hero_abilities(level)
}

/// The player's Auto Use Hero Abilities toggle.
pub fn auto_hero_abilities<M: Mem + ?Sized>(c: &mut M, level: Ptr) -> R<bool> {
    let home = c.ptr(level, 0x50, "level+0x50")?;
    let list = c.ptr(home, 0xf8, "level+0x50 → +0xf8 list")?;
    if c.i32(list, 0xc, "+0xf8 list count")? < 0x24 {
        return Ok(false);
    }
    let base = c.ptr(list, 0, "+0xf8 list data")?;
    Ok(c.i32(base, 0x8c, "+0xf8 list[35]")? != 0)
}

/// Whether a fired ability saves the victim, who is then left with 1 HP.
pub fn lethal_ability(c: &mut impl HitCalls, comp: Ptr, owner: Ptr) -> R<bool> {
    let list = abilities(c, comp)?;
    let mut saved = false;
    for &ab in &list {
        if worn(c, ab)? {
            let counts = c.u8(ab, 0xc8, "ability+0xc8 healed")? == 0 || prop(c, ab, 0x1f)?;
            saved |= input(c, ab)? && counts;
        }
    }
    if !saved && is_hero(c, owner)? {
        for &ab in &list {
            if !worn(c, ab)? && c.u8(ab, 0xce, "ability+0xce pending")? != 0 {
                input(c, ab)?;
            }
        }
        return Ok(false);
    }
    for &ab in &list {
        if !worn(c, ab)? {
            input(c, ab)?;
        }
    }
    if saved {
        for &ab in &list {
            gear_once(c, ab)?;
        }
    }
    Ok(saved)
}

/// Does nothing unless the level simulates player input on death and the owner is alive.
fn input(c: &mut impl HitCalls, ab: Ptr) -> R<bool> {
    if lv_u8(c, ab, 0x1b0)? == 0 {
        return Ok(false);
    }
    c.death_input(ab)
}

/// True for worn items that heal and for abilities with certain healing or survival properties.
fn worn(c: &mut impl HitCalls, ab: Ptr) -> R<bool> {
    if prop(c, ab, 0x28)? || prop(c, ab, 0x1f)? {
        return Ok(true);
    }
    let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
    if c.get_type(owner)? != 1 {
        return Ok(false);
    }
    let lv = c.ptr(ab, 0x10, "ability+0x10 level data")?;
    Ok(c.gear_heal(owner, lv)? > 0)
}

fn gear_once(c: &mut impl HitCalls, ab: Ptr) -> R<()> {
    let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
    if c.u8(ab, 0xc9, "ability+0xc9")? != 0 || lv_u8(c, ab, 0x168)? != 0 || c.get_type(owner)? != 1 {
        return Ok(());
    }
    c.write(ab + 0xc9, 1, 1, "ability+0xc9")?;
    let lv = c.ptr(ab, 0x10, "ability+0x10 level data")?;
    gear_heal(c, owner, lv).map(drop)
}

/// Returns whether the ability activated or started its pre-activation.
pub fn simulated_input(c: &mut impl ArrowCalls, ab: Ptr) -> R<bool> {
    let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
    if lv_u8(c, ab, 0x1b0)? == 0 || !hp_0_test(c, owner)? {
        return Ok(false);
    }
    if is_hero(c, owner)? {
        let cd = lv_i32(c, ab, 0x2b8)?;
        charge_ratio(c, owner, cd.wrapping_mul(0x3c) / 4000)?;
    }
    let now = c.i32(ab, 0xf0, "ability+0xf0 clock")?;
    c.set_i32(ab, 0xe8, now, "ability+0xe8 input at")?;
    let fire = if c.u8(ab, 0xca, "ability+0xca active")? == 0 && triggers(c, ab)? {
        true
    } else {
        c.u8(ab, 0xce, "ability+0xce pending")? != 0
    };
    if !fire {
        return Ok(false);
    }
    let d = c.ptr(ab, 0x18, "ability+0x18 data")?;
    let n = c.i32(ab, 0x114, "ability+0x114 activations")?;
    let delayed = delay_effect(c, ab, d, n)? || data_has_property(c, d, 0x2a)?;
    if c.u8(ab, 0xce, "ability+0xce pending")? == 0 && delayed && lv_i32(c, ab, 0x130)? > 0 {
        delay_gate(c, ab)?;
        return Ok(true);
    }
    c.write(ab + 0xce, 1, 0, "ability+0xce pending")?;
    activate(c, ab)?;
    set_active(c, ab, owner)?;
    if c.i32(ab, 0x148, "ability+0x148 deactivation criteria")? >> 5 & 1 != 0 {
        deactivate(c, ab)?;
    }
    Ok(true)
}

/// Per level, whether each entry of the pre-activation delay effect list is set.
const DELAY_EFFECT: u64 = 0x10810;

/// Whether entry `i` of `PreActivationDelayEffect` is set, with `i` clamped to the list.
fn delay_effect(c: &mut impl Mem, ab: Ptr, d: Ptr, i: i32) -> R<bool> {
    let n = c.i32(d, 0x124, "ability data+0x124 count")?;
    if n == 0 {
        return Ok(false);
    }
    let i = if i < 1 { 0 } else { i.min(n - 1) };
    Ok(lv_i32(c, ab, DELAY_EFFECT + i as u64)? != 0)
}

fn charge_ratio(c: &mut impl Mem, ch: Ptr, div: i32) -> R<()> {
    let data = c.ptr(ch, 0x18, "char+0x18 data")?;
    let lvl = c.i32(ch, 0x140, "char+0x140 level")?;
    let cap = c.level_word(data, 0x540, lvl, "CharacterData+0x540")? as i32;
    if cap == 0 {
        return Ok(());
    }
    let v = if div != 0 { c.i32(ch, 0x174, "char+0x174")? / div } else { 0 };
    c.set_i32(ch, 0x170, v.min(cap), "char+0x170")
}
