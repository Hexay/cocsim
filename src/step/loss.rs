//! Target loss: a raised loss clears the slot and sets a delay before the next pick, and a held target that is invalid,
//! cloaked or out of abort range is dropped.
use super::super::ability::immunity_check;
use super::super::mem::{Ptr, R};
use super::super::object::{hitpoint_getter, combat_getter, modifier_lookup, movement_getter};
use super::super::range::in_range;
use super::super::valid::valid;
use super::super::vt::{data_type, flies};
use super::slot::{Slot, target};
use super::{COOL, GOAL, KILL_COOL, LOCK, PENDING, StepCalls, TARGET, WIND, damaging, hash, kill_switch, re_evaluate, set_ptr, set_u8};

pub(super) fn consume(c: &mut impl StepCalls, combat: Ptr, s: &Slot) -> R<()> {
    set_u8(c, combat + s.i, PENDING, 0, "pending")?;
    set_u8(c, combat, 0x2a1, 0, "+0x2a1")?;
    clear_target(c, combat, s)?;
    set_ptr(c, combat, 0x338, 0, "+0x338")?;
    if s.lose {
        return c.set_i32(s.b, LOCK, s.lock, "lock");
    }
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let h = hash(c, owner, 0)?;
    let m = c.i32(combat, 0x2a8, "combat+0x2a8 retarget mod")?;
    c.set_i32(s.b, LOCK, if m == 0 { h } else { h % m }, "lock")
}

fn clear_target(c: &mut impl StepCalls, combat: Ptr, s: &Slot) -> R<()> {
    set_ptr(c, s.t, TARGET, 0, "target")?;
    set_ptr(c, combat, GOAL, 0, "goal")
}

pub(super) fn validity(c: &mut impl StepCalls, combat: Ptr, owner: Ptr, s: &Slot) -> R<()> {
    let t = target(c, s)?;
    if t == 0 {
        return Ok(());
    }
    let mut drop = push_abort(c, combat, owner, t)?;
    // `TargetAlwaysValidDuringAttack` skips the validity test during a wind-up with no cooldown.
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let attacking = c.i32(s.b, WIND, "wind")? >= 1 && c.i32(s.b, COOL, "cool")? < 1;
    let always = data != 0 && c.u8(data, 0x25f, "data+0x25f TargetAlwaysValidDuringAttack")? != 0 && attacking;
    if !always {
        drop |= !valid(c, combat, t)?;
    }
    let cloaked = c.untargetable_test(t)?;
    if !drop && cloaked {
        drop = cloak_drop(c, combat, owner, t)?;
    }
    let goal = c.ptr(combat, GOAL, "combat+0x78 goal")?;
    if goal != 0 {
        drop |= !valid(c, combat, goal)?;
    }
    if drop { lose_target(c, combat, owner, s) } else { Ok(()) }
}

/// A firing unit drops a target that is past the abort range while either side is leaping, unless its activation delay
/// is running.
fn push_abort(c: &mut impl StepCalls, combat: Ptr, owner: Ptr, t: Ptr) -> R<bool> {
    let pct = kill_switch(c, 0x74)?;
    if pct < 0x65 {
        return Ok(false);
    }
    let firing = c.i32(combat, COOL, "cool")? > 0 || c.u8(combat, 0x280, "combat+0x280 attacked")? != 0;
    if !firing || c.i32(combat, 0x478, "combat+0x478 activation delay")? > 0 {
        return Ok(false);
    }
    let leaps = |c: &mut _, o: Ptr| -> R<bool> {
        let m = movement_getter(c, o)?;
        Ok(m != 0 && super::super::mem::Mem::i32(c, m, 0x5c, "mov+0x5c leap")? > 0)
    };
    if !leaps(c, t)? && !leaps(c, owner)? {
        return Ok(false);
    }
    Ok(!in_range(c, combat, t, pct)?)
}

/// A cloaked target is kept by a healer or a merging twin. A damaging unit drops it if it is on its own team or the
/// unit cannot see cloaked targets.
fn cloak_drop(c: &mut impl StepCalls, combat: Ptr, owner: Ptr, t: Ptr) -> R<bool> {
    let team = |c: &mut _, o: Ptr, none: i32| -> R<i32> {
        let hp = hitpoint_getter(c, o)?;
        if hp == 0 { Ok(none) } else { super::super::mem::Mem::i32(c, hp, 0x14, "hitpoint+0x14 team") }
    };
    let own = team(c, owner, -1)?;
    let theirs = team(c, t, -2)?;
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    if re_evaluate(c, data)? && own == theirs
        && c.ptr(t, 0x18, "obj+0x18 data")? == c.ptr(owner, 0x18, "obj+0x18 data")?
    {
        return Ok(false);
    }
    if !damaging(c, combat)? {
        return Ok(false);
    }
    let mods = modifier_lookup(c, owner)?;
    let sight = mods != 0 && c.sees_cloaked(mods)?;
    Ok(own == theirs || !sight)
}

/// Clears the lost target. Characters get the kill cooldown and usually a random retarget delay, and a flying hero
/// leading a group waits for its slowest member.
fn lose_target(c: &mut impl StepCalls, combat: Ptr, owner: Ptr, s: &Slot) -> R<()> {
    clear_target(c, combat, s)?;
    let character = c.get_type(owner)? == 1;
    let mut burrowed = false;
    if character {
        let mov = movement_getter(c, owner)?;
        if mov != 0 && c.u8(mov, 0x198, "mov+0x198 underground")? != 0 {
            let level = c.ptr(owner, 8, "obj+0x8 level")?;
            burrowed = !c.refresh_delay_flag(level)?;
        }
        let mods = modifier_lookup(c, owner)?;
        let cool = if mods != 0 && immunity_check(c, mods, 0x60)? {
            crate::ability::kill_cooldown_override(c, mods)?
        } else {
            let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
            c.i32(data, 0x268, "data+0x268 TargetKilledCooldownTimer")?
        };
        if cool >= 1 {
            c.set_i32(s.b, KILL_COOL, cool, "kill cooldown")?;
        }
    }
    if c.get_type(owner)? == 1 && damaging(c, combat)? && !(burrowed || hero(c, owner)?) {
        let h = hash(c, owner, 0)? as u32;
        c.set_i32(s.b, LOCK, (h % 800 + 200) as i32, "lock")?;
    }
    if !hero(c, owner)? || !flies(c, owner)? || c.i32(combat, 0x38c, "combat+0x38c group count")? == 0 {
        return Ok(());
    }
    if kill_switch(c, 0x58)? < 1 {
        return Ok(());
    }
    let list = c.ptr(combat, 0x380, "combat+0x380 group")?;
    let mut wait = 0;
    let mut j = 0u64;
    while (j as i64) < c.i32(combat, 0x38c, "combat+0x38c group count")? as i64 {
        let m = c.ptr(list, 8 * j, "group member")?;
        j += 1;
        let mc = combat_getter(c, m)?;
        if mc == 0 || c.frozen(m)? || c.u8(mc, 0x281, "member combat+0x281")? != 0 || c.ptr(mc, TARGET, "member target")? != 0 {
            continue;
        }
        wait = wait.max(c.i32(mc, LOCK, "member lock")?);
    }
    if wait > 0 {
        let cap = kill_switch(c, 0x58)?;
        c.set_i32(s.b, LOCK, cap.min(wait + 0x40), "lock")?;
    }
    Ok(())
}

fn hero(c: &mut impl StepCalls, owner: Ptr) -> R<bool> {
    let data = c.ptr(owner, 0x18, "obj+0x18 data")?;
    Ok(data_type(c, data)? == 0x1b)
}
