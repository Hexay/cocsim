//! Target re-scan: a slot with no cooldown, lock or busy flag looks for a target again, validates it and locks the pick
//! for 500.
use super::super::mem::{Ptr, R};
use super::super::object::{can_move, hitpoint_getter, modifier_lookup, movement_getter};
use super::super::ability::immunity_check;
use super::super::range::{attack_range, level_index};
use super::super::valid::valid;
use super::slot::{Slot, target};
use super::{BURST, COOL, FORGET, GOAL, KILL_COOL, LOCK, StepCalls, WIND, cooldown, damaging, kill_switch, re_evaluate, set_ptr};

/// false: the step returns here (a builder keeps repairing its damaged, visible target).
pub(super) fn gate(c: &mut impl StepCalls, combat: Ptr, mov: Ptr, s: &Slot, flag: bool) -> R<bool> {
    if c.i32(s.b, KILL_COOL, "kill cooldown")? != 0 {
        return Ok(true);
    }
    let t = target(c, s)?;
    if t != 0 {
        let sticky = damaging(c, combat)? || c.ptr(combat, 0x498, "combat+0x498 master")? == t;
        if sticky {
            let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
            if !re_evaluate(c, data)? || c.u8(combat, 0x280, "combat+0x280 attacked")? != 0 {
                return Ok(true);
            }
        }
    }
    if c.i32(s.b, LOCK, "lock")? != 0 || s.blocked || c.u8(combat, 0x282, "combat+0x282 busy")? != 0 {
        return Ok(true);
    }
    if c.ptr(combat, 0x4a0, "combat+0x4a0 builder hut")? != 0 {
        let t = target(c, s)?;
        let hp = if t == 0 { 0 } else { hitpoint_getter(c, t)? };
        if hp != 0 && c.i32(hp, 0x20, "hitpoint+0x20 hp")? != c.i32(hp, 0x1c, "hitpoint+0x1c max")?
            && !c.untargetable_test(t)?
        {
            return Ok(false);
        }
    }
    if c.global_u8(0x26d)? != 0 || splash_keeps_wind(c, combat)? {
        reset_if_empty(c, combat, s)?;
    }
    set_ptr(c, combat, GOAL, 0, "goal")?;
    c.find_target_call(combat, s.i as u32, s.old, flag)?;
    after(c, combat, mov, s)?;
    Ok(true)
}

/// With `RESTART_ATTACK_TIMER_ON_AREA_DAMAGE_TURRETS` off, a stationary splash attacker keeps its wind-up. Returns
/// whether the reset runs.
fn splash_keeps_wind(c: &mut impl StepCalls, combat: Ptr) -> R<bool> {
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let mut r = c.i32(data, 0x2c, "data+0x2c DamageRadius")?;
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let mods = modifier_lookup(c, owner)?;
    if mods != 0 && immunity_check(c, mods, 0x11)? {
        r = c.damage_radius_override(mods)?;
    }
    Ok(r == 0 || can_move(c, combat)?)
}

fn reset_if_empty(c: &mut impl StepCalls, combat: Ptr, s: &Slot) -> R<()> {
    if target(c, s)? != 0 {
        return Ok(());
    }
    c.set_i32(s.b, WIND, 0, "wind")?;
    if c.i32(s.b, BURST, "burst")? != 0 {
        let v = cooldown(c, combat)?;
        c.set_i32(s.b, COOL, v, "cool")?;
    }
    c.set_i32(s.b, BURST, 0, "burst")
}

fn after(c: &mut impl StepCalls, combat: Ptr, mov: Ptr, s: &Slot) -> R<()> {
    // A mover whose old target is still valid and in range keeps walking. The valid test runs last because it writes
    // the aim point.
    let t = target(c, s)?;
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let om = movement_getter(c, owner)?;
    let keep = t != 0 && t == s.start && movement_getter(c, t)? == 0 && om != 0 && same_range(c, combat)?
        && can_move(c, combat)? && c.fec728(om)? && valid(c, combat, s.start)?;
    if keep {
        let v = c.global_i32(0x270)?;
        c.set_i32(s.b, FORGET, v, "forget timer")?;
    } else {
        validate(c, combat, mov, s)?;
    }
    let t = target(c, s)?;
    if mov != 0 && t == 0 {
        c.home_walk(mov)?;
    }
    let t = target(c, s)?;
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    if t == 0 || (t != s.old && re_evaluate(c, data)?) {
        c.set_i32(s.b, WIND, 0, "wind")?;
        if c.i32(s.b, BURST, "burst")? != 0 {
            let v = cooldown(c, combat)?;
            c.set_i32(s.b, COOL, v, "cool")?;
        }
        c.set_i32(s.b, BURST, 0, "burst")?;
    }
    c.set_i32(s.b, LOCK, 500, "lock")
}

/// Live config +0x64 set and the attack range at the level index equal to data +0xc (the base AttackRange).
fn same_range(c: &mut impl StepCalls, combat: Ptr) -> R<bool> {
    if kill_switch(c, 0x64)? == 0 {
        return Ok(false);
    }
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let level = c.ptr(owner, 8, "obj+0x8 level")?;
    let idx = level_index(c, level)?;
    let r = attack_range(c, combat, Some(idx), false)?;
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    Ok(r == c.i32(data, 0xc, "data+0xc AttackRange")?)
}

/// A valid new target re-plans the walk. An invalid one is cleared.
fn validate(c: &mut impl StepCalls, combat: Ptr, mov: Ptr, s: &Slot) -> R<()> {
    let t = target(c, s)?;
    if t == 0 {
        return Ok(());
    }
    if !valid(c, combat, t)? {
        return set_ptr(c, s.t, super::TARGET, 0, "target");
    }
    if mov != 0 {
        c.replan(mov)?;
    }
    let n = c.i32(combat, 0x240, "combat+0x240 targets taken")?;
    c.set_i32(combat, 0x240, n.wrapping_add(1), "+0x240")
}
