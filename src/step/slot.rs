//! The per-slot loop of the combat step: spawn wait, flags, group and master rules, then target loss, validity and
//! re-scan.
use super::super::mem::{Mem, Ptr, R};
use super::super::object::{hitpoint_getter, modifier_lookup, movement_getter};
use super::super::ability::{fight_with_groups, immunity_check};
use super::{GOAL, PENDING, StepCalls, TARGET, WIND, hold, loss, master, scan, set_ptr, set_u8};

/// What one slot's arms decided before the loss block.
pub(super) struct Slot {
    pub i: u64,
    /// combat + 8i (target) and combat + 4i (per-slot words)
    pub t: Ptr,
    pub b: Ptr,
    /// [sp+0x28]: the slot target on entry; [x29−0x28]: goal +0x78, else that target (the scan's `old`)
    pub start: Ptr,
    pub old: Ptr,
    /// w27: movement blocked (+0x19c) or in a dropping leap
    pub blocked: bool,
    /// w25: raise a loss (forget timer ran out, hold failed, master arm)
    pub lose: bool,
    /// w28: the pick lock a raised loss stores
    pub lock: i32,
}

pub(super) fn slots(c: &mut impl StepCalls, combat: Ptr, mov: Ptr, flag: bool) -> R<()> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let mut i = 0u64;
    while (i as i64) < c.i32(combat, 0x24, "combat+0x24 slots")? as i64 {
        if !one(c, combat, owner, mov, flag, i)? {
            return Ok(());
        }
        i += 1;
    }
    Ok(())
}

/// Handles one slot. False ends the whole step.
fn one(c: &mut impl StepCalls, combat: Ptr, owner: Ptr, mov: Ptr, flag: bool, i: u64) -> R<bool> {
    let t = combat + 8 * i;
    // A character still spawning holds no target.
    if c.get_type(owner)? == 1
        && (c.i32(owner, 0x144, "char+0x144 spawn delay")? > 0 || c.i32(owner, 0x148, "char+0x148")? >= 1)
    {
        set_ptr(c, t, TARGET, 0, "target")?;
        return set_ptr(c, combat, GOAL, 0, "goal").map(|_| true);
    }
    let b = combat + 4 * i;
    let lose = forget_ran_out(c, combat, owner, t, b)?;
    let blocked = blocked(c, owner)?;
    let start = c.ptr(t, TARGET, "target")?;
    let goal = c.ptr(combat, GOAL, "combat+0x78 goal")?;
    let mut s = Slot { i, t, b, start, old: if goal != 0 { goal } else { start }, blocked, lose, lock: 0 };
    if !defender(c, owner)? && groups(c, combat, owner)? && !s.blocked && c.ptr(combat, 0x4b0, "combat+0x4b0 forced")? == 0 {
        hold::hold(c, combat, owner, &mut s)?;
    }
    let scan_flag = match master::master(c, combat, owner, &mut s)? {
        Some(lock) => {
            s.lock = lock;
            true
        }
        None if s.lose || flag => s.lose,
        None => false,
    };
    s.lose = s.lose || flag || scan_flag;
    if s.lose {
        set_u8(c, combat + i, PENDING, 1, "pending")?;
        set_u8(c, combat, 0x2a1, 0, "+0x2a1")?;
    }
    if c.u8(combat + i, PENDING, "pending loss")? != 0 {
        loss::consume(c, combat, &s)?;
    }
    loss::validity(c, combat, owner, &s)?;
    scan::gate(c, combat, mov, &s, scan_flag)
}

/// A walking unit whose forget timer ran out loses its target, unless busy or a Wall Breaker holding to its wall
/// preference.
fn forget_ran_out(c: &mut impl StepCalls, combat: Ptr, owner: Ptr, t: Ptr, b: Ptr) -> R<bool> {
    if c.ptr(t, TARGET, "target")? == 0 || c.i32(b, super::FORGET, "forget timer")? != 0 {
        return Ok(false);
    }
    let mov = movement_getter(c, owner)?;
    if mov == 0 || c.i32(mov, 0xa0, "mov+0xa0 base speed")? < 1 {
        return Ok(false);
    }
    if c.u8(combat, 0x27d, "combat+0x27d")? == 0 {
        let pref = c.ptr(combat, 0x230, "combat+0x230 PreferredTarget")?;
        if pref != 0 && c.vcall_38(pref)? == 6 && c.u8(pref, 0x71, "PreferredTarget+0x71")? != 0 {
            return Ok(false);
        }
    }
    Ok(c.u8(combat, 0x282, "combat+0x282 busy")? == 0)
}

/// True on a blocked subtile, or during a falling leap when `REPATH_DURING_FLY` is off.
fn blocked(c: &mut impl StepCalls, owner: Ptr) -> R<bool> {
    let mov = movement_getter(c, owner)?;
    if mov != 0 && c.u8(mov, 0x19c, "mov+0x19c blocked")? != 0 {
        return Ok(true);
    }
    if c.global_u8(0x88)? != 0 {
        return Ok(false);
    }
    let mov = movement_getter(c, owner)?;
    if mov == 0 || c.u8(mov, 0x64, "mov+0x64 leaping")? == 0 {
        return Ok(false);
    }
    Ok(c.i32(mov, 0x5c, "mov+0x5c leap")? > 0)
}

/// Defenders skip the group hold.
fn defender(c: &mut impl StepCalls, owner: Ptr) -> R<bool> {
    let hp = hitpoint_getter(c, owner)?;
    Ok(hp != 0 && c.i32(hp, 0x14, "hitpoint+0x14 team")? == 1)
}

/// The ability override, else the unit's own FightWithGroups flag.
fn groups(c: &mut impl StepCalls, combat: Ptr, owner: Ptr) -> R<bool> {
    let mods = modifier_lookup(c, owner)?;
    if mods != 0 && immunity_check(c, mods, 0x26)? {
        return fight_with_groups(c, mods);
    }
    Ok(c.u8(combat, 0x2a4, "combat+0x2a4 groups")? != 0)
}

/// Wind of slot `s` above 0x40: the hold / master arms keep a winding slot.
pub(super) fn winding(c: &mut impl StepCalls, s: &Slot) -> R<bool> {
    Ok(c.i32(s.b, WIND, "wind")? > 0x40)
}

pub(super) fn target(c: &mut impl Mem, s: &Slot) -> R<Ptr> {
    c.ptr(s.t, TARGET, "target")
}
