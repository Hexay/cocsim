//! Pets and their master: a dead master is replaced or dropped, and a living one keeps the pet on its target or calls
//! it back.
use super::super::ability::immunity_check;
use super::super::mem::{Ptr, R};
use super::super::object::{combat_getter, hp_0_test, modifier_lookup, movement_getter};
use super::super::range::{in_range, reach};
use super::super::valid::valid;
use super::super::vt::{data_type, flies, master_d2};
use super::slot::{Slot, target, winding};
use super::{GOAL, StepCalls, TARGET, damaging, set_ptr, set_u8};

/// Some(lock) means a loss was raised and goes straight to the loss handling. None continues with `s` updated.
pub(super) fn master(c: &mut impl StepCalls, combat: Ptr, owner: Ptr, s: &mut Slot) -> R<Option<i32>> {
    let master = c.ptr(combat, 0x498, "combat+0x498 master")?;
    if master == 0 || !c.vcall_118(master)? {
        return Ok(None);
    }
    if hp_0_test(c, master)? || !c.vcall_118(owner)? {
        if s.blocked {
            return Ok(None);
        }
        return keep_check(c, combat, owner, master, s);
    }
    let odata = c.ptr(owner, 0x18, "obj+0x18 data")?;
    if data_type(c, odata)? == 0x48 {
        let m = c.master_re_find(combat)?;
        set_ptr(c, combat, 0x498, m, "+0x498 master")?;
    } else {
        set_ptr(c, combat, 0x498, 0, "+0x498 master")?;
    }
    c.set_i32(combat, 0x32c, 0, "+0x32c leash")?;
    set_u8(c, combat, 0x4a8, 0, "+0x4a8")?;
    let t = target(c, s)?;
    if t == 0 || !wall(c, t)? {
        return Ok(None);
    }
    wall_drop(c, combat, owner)
}

/// Only wall buildings count.
fn wall(c: &mut impl StepCalls, obj: Ptr) -> R<bool> {
    if c.get_type(obj)? != 0 {
        return Ok(false);
    }
    let data = c.ptr(obj, 0x18, "obj+0x18 data")?;
    Ok(c.def_word(data, super::super::mem::DEF_CLASS_71, "BuildingClass+0x71")? != 0)
}

/// A wall target is dropped with a 64 ms wait, unless a ground pet is still walking to its goal.
fn wall_drop(c: &mut impl StepCalls, combat: Ptr, owner: Ptr) -> R<Option<i32>> {
    if flies(c, owner)? {
        return Ok(Some(0x40));
    }
    let mov = movement_getter(c, owner)?;
    if moving(c, mov)? || c.ptr(combat, GOAL, "combat+0x78 goal")? == 0 {
        return Ok(Some(0x40));
    }
    Ok(None)
}

fn moving(c: &mut impl StepCalls, mov: Ptr) -> R<bool> {
    let lim = if c.global_u8(0x89)? == 0 { 0 } else { 10000 };
    Ok(c.i32(mov, 0x160, "mov+0x160")? > lim)
}

/// `PreferredTarget`, or the ability override.
fn preferred(c: &mut impl StepCalls, combat: Ptr) -> R<Ptr> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let mods = modifier_lookup(c, owner)?;
    if mods != 0 && immunity_check(c, mods, 0x12)? {
        return c.ability_preferred_target(mods);
    }
    c.ptr(combat, 0x230, "combat+0x230 PreferredTarget")
}

/// `PreferHeroes`, or the ability override.
fn prefer_heroes(c: &mut impl StepCalls, combat: Ptr) -> R<bool> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let mods = modifier_lookup(c, owner)?;
    if mods != 0 && immunity_check(c, mods, 0x6d)? {
        return c.prefer_heroes_override(mods);
    }
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    Ok(c.u8(data, 0x249, "data+0x249 PreferHeroes")? != 0)
}

fn prefer_master(c: &mut impl StepCalls, combat: Ptr) -> R<bool> {
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    Ok(c.u8(data, 0x24a, "data+0x24a PreferMasterTarget")? != 0 || c.u8(combat, 0x4a8, "combat+0x4a8")? != 0)
}

/// Leash test: (+0x32c + reach)² below the master's d² to the goal.
fn past_leash(c: &mut impl StepCalls, combat: Ptr, owner: Ptr, goal: Ptr, master: Ptr) -> R<bool> {
    let mov = movement_getter(c, owner)?;
    let r = reach(c, mov, goal)?;
    let leash = c.i32(combat, 0x32c, "combat+0x32c leash")?.wrapping_add(r);
    let fl = flies(c, owner)?;
    let d = master_d2(c, fl, goal, master)?;
    Ok(leash.wrapping_mul(leash) < d)
}

/// A damaging pet follows its master's target.
fn keep_check(c: &mut impl StepCalls, combat: Ptr, owner: Ptr, master: Ptr, s: &mut Slot) -> R<Option<i32>> {
    if !damaging(c, combat)? {
        return Ok(None);
    }
    let goal = match c.ptr(combat, GOAL, "combat+0x78 goal")? {
        0 => target(c, s)?,
        g => g,
    };
    let mc = combat_getter(c, master)?;
    let mt = c.ptr(mc, TARGET, "master target")?;
    let go = if mt == goal && preferred(c, combat)? == 0 { prefer_heroes(c, combat)? } else { true };
    if goal == 0 || !go {
        return Ok(None);
    }
    if winding(c, s)? && in_range(c, combat, goal, 100)? {
        return Ok(None);
    }
    if preferred(c, combat)? != 0 || prefer_heroes(c, combat)? || prefer_master(c, combat)? {
        return list_arm(c, combat, owner, master, mt, goal, s);
    }
    if wall(c, goal)? {
        if let Some(l) = wall_drop(c, combat, owner)? {
            return Ok(Some(l));
        }
    }
    // Past the leash, the master's target takes over if it is a valid enemy.
    if !past_leash(c, combat, owner, goal, master)? || mt == 0 {
        return Ok(None);
    }
    if c.layer_test(combat, mt)? && valid(c, combat, mt)? {
        let cf = c.char_filter(combat, mt)?;
        s.lose |= cf;
        if cf {
            s.lock = 0x40;
        }
    }
    Ok(None)
}

/// `PreferMasterTarget`: searches around the goal again, and a suitable candidate raises a loss.
fn list_arm(c: &mut impl StepCalls, combat: Ptr, owner: Ptr, master: Ptr, mt: Ptr, goal: Ptr, s: &mut Slot) -> R<Option<i32>> {
    let bucket = c.hero_candidate_bucket(combat, goal)?;
    let in_b = prefer_heroes(c, combat)? && prefer_master(c, combat)? && bucket == combat + 0xd0;
    let far = mt != goal && past_leash(c, combat, owner, goal, master)?;
    if bucket == combat + 0xf0 || far || in_b {
        c.gather_call(combat, s.i as u32, goal, false)?;
        let b = if far { c.i32(combat, 0xe4, "list B count")? } else { 0 };
        if b | c.i32(combat, 0xc4, "list A count")? != 0 {
            s.lock = 0x40;
            s.lose = true;
        }
    }
    Ok(None)
}
