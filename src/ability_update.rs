//! The per-step ability update: activation, deactivation and the effects of active abilities. Unhandled branches stop
//! as `missing`.
use super::ability::data_has_property;
use super::ability_activate::{activate, lv_i32, lv_u8};
use super::ability_arrow::ArrowCalls;
use super::ability_boost::{combat_boost, heal_pulse, percent_health_increase};
use super::ability_ends::ends;
use super::ability_deactivate::deactivate;
use super::ability_spawn::damage_spawn_release;
use super::ability_spell::aura_spell;
use super::char_state::no_clip;
use super::mem::{Mem, Ptr, R};
use super::ability_conditions::condition;
use super::ability_gates::{delay_gate, duration_gate};
use super::object::{combat_getter, hp_0_test, movement_getter};
use super::target_tests::is_hero;

/// +0x114 below MaxActivations (+0x158[lvl], 0 = unlimited).
pub(super) fn below_max(c: &mut impl Mem, ab: Ptr) -> R<bool> {
    let max = lv_i32(c, ab, 0x158)?;
    Ok(c.i32(ab, 0x114, "ability+0x114 activations")? < max || max == 0)
}

/// ActivationCooldown (+0x2b8[lvl]) − (+0xf0 − +0x104).
pub(super) fn cooldown_left(c: &mut impl Mem, ab: Ptr) -> R<i32> {
    let cd = lv_i32(c, ab, 0x2b8)?;
    let now = c.i32(ab, 0xf0, "ability+0xf0 clock")?;
    Ok(cd.wrapping_sub(now).wrapping_add(c.i32(ab, 0x104, "ability+0x104 cooldown start")?))
}

/// Abilities set to activate on becoming targetable get their trigger condition for one update.
pub fn becoming_targetable(c: &mut impl ArrowCalls, mods: Ptr) -> R<()> {
    for ab in c.ptr_list(mods, 0x18, 0x24, "abilities+0x18 list")? {
        if lv_u8(c, ab, 0x1f0)? != 0 {
            c.write(ab + 0xd4, 1, 1, "ability+0xd4 becoming targetable")?;
            update(c, ab)?;
            c.write(ab + 0xd4, 1, 0, "ability+0xd4 becoming targetable")?;
        }
    }
    Ok(())
}

pub fn update(c: &mut impl ArrowCalls, ab: Ptr) -> R<()> {
    if lv_i32(c, ab, 0x130)? > 0 && delay_gate(c, ab)? {
        return Ok(());
    }
    if lv_i32(c, ab, 0x138)? > 0 {
        duration_gate(c, ab)?;
        if c.u8(ab, 0xd0, "ability+0xd0 held")? != 0 {
            return Ok(());
        }
    }
    if c.u8(ab, 0xca, "ability+0xca active")? != 0 {
        if !triggers(c, ab)? {
            deactivate(c, ab)?;
        }
    } else if triggers(c, ab)? {
        activate(c, ab)?;
    }
    // A one-shot activation has already ended.
    if c.u8(ab, 0xca, "ability+0xca active")? == 0 {
        return Ok(());
    }
    let d = c.ptr(ab, 0x18, "ability+0x18 data")?;
    if !data_has_property(c, d, 0x32)? {
        damage_spawn_release(c, ab, d)?;
    }
    if data_has_property(c, d, 0x35)? {
        heal_pulse(c, ab, d)?;
    }
    if c.u8(ab, 0xca, "ability+0xca active")? != 0 {
        let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
        let level = c.ptr(owner, 8, "obj+0x8 level")?;
        // True on the sub-steps that are also logic ticks.
        let logic = c.level_clock(level)?.wrapping_add(1) & 3 == 0;
        combat_boost(c, ab, d, logic)?;
    }
    if data_has_property(c, d, 0x4a)? {
        percent_health_increase(c, ab, d)?;
    }
    aura_spell(c, ab)?;
    let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
    if data_has_property(c, d, 0x1c)? && c.get_type(owner)? == 1 {
        no_clip(c, owner, 2)?;
    }
    c.dash_scan(ab)?;
    if data_has_property(c, d, 0x3d)? {
        c.attach_follow(ab)?;
    }
    Ok(())
}

/// Whether an inactive ability may activate, or an active one stays on.
pub(super) fn triggers(c: &mut impl Mem, ab: Ptr) -> R<bool> {
    let lv = c.ptr(ab, 0x10, "ability+0x10 level data")?;
    if c.u8(lv, 0xf9, "level data+0xf9")? != 0 {
        return Ok(false);
    }
    if c.u8(ab, 0xca, "ability+0xca active")? != 0 {
        if ends_now(c, ab)? {
            return Ok(false);
        }
    } else if !may_activate(c, ab)? {
        return Ok(false);
    }
    let src = c.ptr(ab, 0x20, "ability+0x20")?;
    if src == 0 || hp_0_test(c, src)? {
        return Ok(true);
    }
    c.write(ab + 0x20, 8, 0, "ability+0x20")?;
    Ok(false)
}

/// End conditions combine with AND, or with OR when the level data says so. With none the ability stays.
fn ends_now(c: &mut impl Mem, ab: Ptr) -> R<bool> {
    let bits = c.i32(ab, 0x148, "ability+0x148 deactivation criteria")? as u32 & 0x3_ffff;
    let (mut all, mut any, mut tested) = (true, false, false);
    for i in (0..=0x11).filter(|i| bits >> i & 1 != 0) {
        let t = ends(c, ab, i)?;
        (all, any, tested) = (all & t, any | t, true);
    }
    let d = c.ptr(ab, 0x18, "ability+0x18 data")?;
    if data_has_property(c, d, 0x5e)? {
        tested = true;
        if dash_over(c, ab)? {
            any = true;
        } else {
            all = false;
        }
    }
    let charge = c.i32(d, 0x268, "ability data+0x268")?;
    if charge > 0 {
        tested = true;
        let full = c.i32(ab, 4, "ability+0x4 charge")?.wrapping_mul(100) / charge > 99;
        (all, any) = (all & full, any | full);
    }
    // the AND / OR choice (level data +0x228) only matters with tests that disagree
    Ok(tested && if all == any { all } else if lv_u8(c, ab, 0x228)? != 0 { any } else { all })
}

/// The dash is over when the forced walk or its path has finished, or the character is inside a bunker.
fn dash_over(c: &mut impl Mem, ab: Ptr) -> R<bool> {
    let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
    let combat = combat_getter(c, owner)?;
    if c.u8(combat, 0x4b8, "combat+0x4b8 override walk")? == 0 {
        return Ok(true);
    }
    let mov = movement_getter(c, owner)?;
    if c.i32(mov, 0x9c, "mov+0x9c path nodes")? == 0 {
        return Ok(true);
    }
    Ok(c.get_type(owner)? == 1 && c.u8(owner, 0x194, "char+0x194")? != 0 && c.u8(owner, 0x195, "char+0x195")? == 0)
}

/// All activation conditions must hold, then the use count and cooldown.
pub(super) fn may_activate(c: &mut impl Mem, ab: Ptr) -> R<bool> {
    let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
    let bits = c.i32(ab, 0x144, "ability+0x144 conditions")? as u32;
    if is_hero(c, owner)? && !hp_0_test(c, owner)? && bits & 0x80 == 0 {
        return Ok(false);
    }
    let mut ok = true;
    for i in (0..=0x15).filter(|i| bits >> i & 1 != 0) {
        let mut b = condition(c, ab, owner, i)?;
        if lv_u8(c, ab, 0x140)? != 0 {
            b &= hp_0_test(c, owner)?;
        }
        ok &= b;
    }
    let under = below_max(c, ab)?;
    if !ok {
        return Ok(false);
    }
    if c.i32(ab, 0x114, "ability+0x114")? != 0 {
        return Ok(cooldown_left(c, ab)? < 1 && under);
    }
    Ok(under)
}
