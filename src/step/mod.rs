//! The per-logic-step combat update that keeps, drops or re-picks the target of every attack slot.
mod hold;
mod leaves;
mod loss;
mod master;
mod scan;
pub mod set_target;
mod slot;

pub use leaves::*;

use super::ability::immunity_check;
use super::find_target::{FindTargetCalls, smart_healer_gate};
use super::mem::{Mem, Ptr, R};
use super::object::{hp_0_test, modifier_lookup, movement_getter};
use super::range::in_range;

/// Per-slot words: target +0x28 + 8i; wind +0x118, cooldown +0x140, burst +0x168, pick lock +0x1a8, forget timer
/// +0x1d0, kill cooldown +0x1f8 at + 4i; pending loss byte +0x297 + i.
pub const TARGET: u64 = 0x28;
pub const GOAL: u64 = 0x78;
pub const WIND: u64 = 0x118;
pub const COOL: u64 = 0x140;
pub const BURST: u64 = 0x168;
pub const LOCK: u64 = 0x1a8;
pub const FORGET: u64 = 0x1d0;
pub const KILL_COOL: u64 = 0x1f8;
pub const PENDING: u64 = 0x297;

/// What the combat step calls outside itself: side effects beyond the combat state.
pub trait StepCalls: FindTargetCalls {
    /// Finds a target for the slot and applies it.
    fn find_target_call(&mut self, combat: Ptr, slot: u32, old: Ptr, flag: bool) -> R<()>;
    /// Fills target candidate lists A, B and C around the master's goal.
    fn gather_call(&mut self, combat: Ptr, slot: u32, old: Ptr, stick: bool) -> R<()>;
    fn frozen(&mut self, obj: Ptr) -> R<bool>;
    fn char_filter(&mut self, combat: Ptr, obj: Ptr) -> R<bool>;
    fn sees_cloaked(&mut self, mods: Ptr) -> R<bool>;
    fn prefer_heroes_override(&mut self, mods: Ptr) -> R<bool>;
    fn damage_radius_override(&mut self, mods: Ptr) -> R<i32>; // DamageRadius override (property 0x11)
    fn cooldown_override(&mut self, mods: Ptr) -> R<i32>; // cooldown override (property 2)
    fn hero_candidate_bucket(&mut self, combat: Ptr, goal: Ptr) -> R<Ptr>;
    fn master_re_find(&mut self, combat: Ptr) -> R<Ptr>;
    fn fec728(&mut self, mov: Ptr) -> R<bool>;
    /// Live config "EnableRefreshTargetDelayForUndergroundUnits" ([[level+0x58]+0x28]+0x140 map).
    fn refresh_delay_flag(&mut self, level: Ptr) -> R<bool>;
    fn forced_drop(&mut self, combat: Ptr) -> R<()>;
    fn target_groups(&mut self, combat: Ptr, flag: bool) -> R<()>;
    fn replan(&mut self, mov: Ptr) -> R<()>;
    fn home_walk(&mut self, mov: Ptr) -> R<()>;
    fn builder_walk(&mut self, combat: Ptr, hut: Ptr) -> R<()>;
    fn builder_home(&mut self, combat: Ptr) -> R<()>;
    fn radius_marks(&mut self, combat: Ptr) -> R<()>;
    /// Resets every ability. Does nothing unless the caller implements it.
    fn abilities_reset(&mut self, mods: Ptr) -> R<()>;
}

pub fn set_ptr(m: &mut impl Mem, base: Ptr, off: u64, v: Ptr, what: &str) -> R<()> {
    m.write(base + off, 8, v, what)
}

pub fn set_u8(m: &mut impl Mem, base: Ptr, off: u64, v: u8, what: &str) -> R<()> {
    m.write(base + off, 1, v as u64, what)
}

/// True for anything but a healer.
pub fn damaging(c: &mut impl StepCalls, combat: Ptr) -> R<bool> {
    Ok(!smart_healer_gate(c, combat)?)
}

/// Clears slot `i`. `target` also clears the target itself.
fn clear_slot(m: &mut impl Mem, combat: Ptr, i: u64, target: bool) -> R<()> {
    let b = combat + 4 * i;
    m.set_i32(b, COOL, 0, "cool")?;
    if target {
        set_ptr(m, combat + 8 * i, TARGET, 0, "target")?;
    }
    m.set_i32(b, BURST, 0, "burst")?;
    m.set_i32(b, LOCK, 0, "lock")?;
    set_u8(m, combat + i, PENDING, 0, "pending")?;
    set_u8(m, combat, 0x2a1, 0, "+0x2a1")?;
    m.set_i32(b, WIND, 0, "wind")
}

fn clear_slots(m: &mut impl Mem, combat: Ptr, target: bool) -> R<()> {
    set_u8(m, combat, 0x280, 0, "+0x280 attacked")?;
    let n = m.i32(combat, 0x24, "combat+0x24 slots")?;
    for i in 0..n.max(0) as u64 {
        clear_slot(m, combat, i, target)?;
    }
    Ok(())
}

pub fn combat_step(c: &mut impl StepCalls, combat: Ptr, flag: bool) -> R<()> {
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    if c.u8(data, 0x24d, "data+0x24d CustomTargetHitBuildingInRange")? != 0 {
        return radius_building(c, combat);
    }
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let mov = movement_getter(c, owner)?;
    let mods = modifier_lookup(c, owner)?;
    if mods != 0 && ability_target(c, mods)? != 0 {
        clear_slots(c, combat, true)?;
        let t = ability_target(c, mods)?;
        set_ptr(c, combat, TARGET, t, "target")?;
        return c.replan(mov);
    }
    if mov != 0 && c.u8(data, 0xdf, "data+0xdf CanAttackWhileMoving")? == 0 && c.ptr(mov, 0x170, "mov+0x170 order")? != 0 {
        return siege_order(c, combat, owner, mov);
    }
    // Some siege machines just take the first object in the team list.
    if is_siege(c, owner)?
        && ((mods != 0 && immunity_check(c, mods, 0x30)?) || c.u8(data, 0xdc, "data+0xdc PenetratingProjectile")? != 0)
    {
        let list = team_list(c, combat)?;
        let t = if c.i32(list, 0x1b4, "team list+0x1b4")? >= 1 {
            let arr = c.ptr(list, 0x1a8, "team list+0x1a8")?;
            c.ptr(arr, 0, "team list[0]")?
        } else {
            0
        };
        return set_ptr(c, combat, TARGET, t, "target");
    }
    let t = c.ptr(combat, TARGET, "target")?;
    if t != 0 && c.u8(combat, 0x291, "combat+0x291 RetargetAfterHit")? != 0 && !in_range(c, combat, t, 100)? {
        c.forced_drop(combat)?;
    }
    damaging(c, combat)?; // the team filter update is not modelled
    if c.u8(combat, 0x2a2, "combat+0x2a2")? != 0 {
        let f = c.u8(combat, 0x2a3, "combat+0x2a3")? != 0;
        return c.target_groups(combat, f);
    }
    if c.u8(data, 0xdd, "data+0xdd TargetGroups")? != 0 {
        return eagle(c, combat);
    }
    builder_hut(c, combat, owner)?;
    slot::slots(c, combat, mov, flag)
}

/// `CustomTargetHitBuildingInRange` buildings mark once, then drop dead targets and those on cooldown.
fn radius_building(c: &mut impl StepCalls, combat: Ptr) -> R<()> {
    if c.u8(combat, 0x2a6, "combat+0x2a6")? == 0 {
        team_list(c, combat)?;
        c.radius_marks(combat)?;
        set_u8(c, combat, 0x2a6, 1, "+0x2a6")?;
    }
    let n = c.i32(combat, 0x24, "combat+0x24 slots")?;
    for i in 0..n.max(0) as u64 {
        let t = c.ptr(combat + 8 * i, TARGET, "target")?;
        if (t != 0 && !hp_0_test(c, t)?) || c.i32(combat + 4 * i, COOL, "cool")? >= 1 {
            set_ptr(c, combat + 8 * i, TARGET, 0, "target")?;
        }
    }
    Ok(())
}

/// A siege machine on a path order does not pick targets until the path ends.
fn siege_order(c: &mut impl StepCalls, combat: Ptr, owner: Ptr, mov: Ptr) -> R<()> {
    if c.u8(mov, 0x1a1, "mov+0x1a1")? == 0 {
        return Ok(());
    }
    if c.u8(owner, 0x194, "char+0x194")? != 0 && c.u8(owner, 0x195, "char+0x195")? == 0 {
        return Ok(());
    }
    // The path is done when no nodes remain.
    if c.i32(mov, 0x9c, "mov+0x9c path nodes")? != 0 {
        return clear_slots(c, combat, false);
    }
    let t = c.ptr(combat, TARGET, "target")?;
    if t != 0 && hp_0_test(c, t)? && in_range(c, combat, t, 100)? {
        return Ok(());
    }
    clear_slots(c, combat, true)?;
    if c.u8(combat, 0x292, "combat+0x292")? == 0 {
        return set_u8(c, combat, 0x292, 1, "+0x292");
    }
    c.replan(mov)?;
    set_u8(c, combat, 0x292, 0, "+0x292")
}

/// Eagle Artillery target groups are searched again when idle or when a loss is pending.
fn eagle(c: &mut impl StepCalls, combat: Ptr) -> R<()> {
    if c.i32(combat, BURST, "burst")? != 0 {
        return Ok(());
    }
    let idle = c.i32(combat, 0x38c, "combat+0x38c group count")? <= 0
        && c.i32(combat, LOCK, "lock")? == 0
        && c.i32(combat, COOL, "cool")? <= 0;
    if !idle && c.u8(combat, PENDING, "pending")? == 0 {
        return Ok(());
    }
    let heals = smart_healer_gate(c, combat)?;
    c.target_groups(combat, heals)?;
    set_u8(c, combat, PENDING, 0, "pending")?;
    c.set_i32(combat, LOCK, 500, "lock")?;
    set_u8(c, combat, 0x2a1, 0, "+0x2a1")?;
    c.set_i32(combat, WIND, 0, "wind")?;
    set_u8(c, combat, 0x280, 0, "+0x280")?;
    if c.i32(combat, BURST, "burst")? != 0 {
        let v = cooldown(c, combat)?;
        c.set_i32(combat, COOL, v, "cool")?;
    }
    c.set_i32(combat, BURST, 0, "burst")
}

/// The full cooldown, from data or the ability override.
pub fn cooldown(c: &mut impl StepCalls, combat: Ptr) -> R<i32> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let mods = modifier_lookup(c, owner)?;
    if mods != 0 && immunity_check(c, mods, 2)? {
        return c.cooldown_override(mods);
    }
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    c.i32(data, 0x20, "data+0x20 cooldown")
}

/// A builder whose home hut fell walks home, then forgets the hut.
fn builder_hut(c: &mut impl StepCalls, combat: Ptr, owner: Ptr) -> R<()> {
    let hut = c.ptr(combat, 0x4a0, "combat+0x4a0 builder hut")?;
    if hut == 0 || hp_0_test(c, hut)? {
        return Ok(());
    }
    let mov = movement_getter(c, owner)?;
    if mov != 0 && c.u8(mov, 0x19c, "mov+0x19c blocked")? != 0 {
        return Ok(());
    }
    if c.u8(combat, 0x2a5, "combat+0x2a5")? == 0 {
        set_ptr(c, combat, TARGET, 0, "target")?;
        set_u8(c, combat, 0x2a5, 1, "+0x2a5")?;
        return c.builder_walk(combat, hut);
    }
    if c.i32(mov, 0x9c, "mov+0x9c path nodes")? == 0 {
        set_ptr(c, combat, 0x4a0, 0, "+0x4a0")?;
        c.builder_home(combat)?;
    }
    Ok(())
}
