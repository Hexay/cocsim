//! Assigning a target to an attack slot and the state changes that follow.
use super::super::ability::{immunity_check, multi_hits_target, multi_targets};
use super::super::find_target::FindTarget;
use super::super::mem::{Mem, Ptr, R};
use super::super::object::modifier_lookup;
use super::super::range::level_index;
use super::{FORGET, GOAL, StepCalls, TARGET, set_ptr};

pub fn set_target(m: &mut impl StepCalls, combat: Ptr, t: Ptr, slot: u32) -> R<()> {
    // `CLEAR_ALERT_STATE_IF_NO_TARGET_FOUND` clears the alert when slot 0 gets no character.
    if slot == 0 && m.i32(combat, 0x23c, "combat+0x23c alert")? > 0 && m.global_u8(0x305)? != 0
        && (t == 0 || m.get_type(t)? != 1)
    {
        m.set_i32(combat, 0x23c, 0, "+0x23c")?;
    }
    m.set_i32(combat, 0x20, 0, "+0x20")?;
    set_ptr(m, combat + 8 * slot as u64, TARGET, t, "target")?;
    set_ptr(m, combat, GOAL, 0, "goal")?;
    let owner = m.ptr(combat, 8, "combat+0x8 owner")?;
    let mods = modifier_lookup(m, owner)?;
    if mods != 0 {
        m.abilities_reset(mods)?;
    }
    if m.u8(combat, 0x295, "combat+0x295")? != 0 {
        m.set_i32(combat, 0x98, 0, "+0x98")?;
    }
    let forget = m.global_i32(0x270)?;
    m.set_i32(combat + 4 * slot as u64, FORGET, forget, "forget timer")?;
    if multi_target(m, combat)? && multi_hits(m, combat)? {
        sync_slot(m, combat, slot)?;
    }
    Ok(())
}

/// A new slot inherits timers from slot 0 and the live slots before it.
fn sync_slot(m: &mut impl Mem, combat: Ptr, slot: u32) -> R<()> {
    let (mut late, mut early) = (m.i32(combat, 0x140, "combat+0x140")?, m.i32(combat, 0x118, "combat+0x118")?);
    let n = m.i32(combat, 0x24, "combat+0x24 slots")?;
    for i in 0..(slot as i32).min(n.max(0)) as u64 {
        if m.ptr(combat + 8 * i, TARGET, "slot target")? != 0 {
            late = late.max(m.i32(combat + 4 * i, 0x140, "slot +0x140")?);
            early = early.min(m.i32(combat + 4 * i, 0x118, "slot +0x118")?);
        }
    }
    let s = combat + 4 * slot as u64;
    m.set_i32(s, 0x140, late, "slot +0x140")?;
    m.set_i32(s, 0x118, early, "slot +0x118")
}

/// The ability override, else `MultiHitsTarget`.
fn multi_hits(m: &mut impl Mem, combat: Ptr) -> R<bool> {
    let owner = m.ptr(combat, 8, "combat+0x8 owner")?;
    let mods = modifier_lookup(m, owner)?;
    if mods != 0 && immunity_check(m, mods, 0x67)? {
        return multi_hits_target(m, mods);
    }
    let data = m.ptr(combat, 0x18, "combat+0x18 data")?;
    Ok(m.u8(data, 0xd4, "data+0xd4 MultiHitsTarget")? != 0)
}

/// The ability override, else `MultiTargets` (a different column in alternate mode).
fn multi_target(m: &mut impl Mem, combat: Ptr) -> R<bool> {
    let owner = m.ptr(combat, 8, "combat+0x8 owner")?;
    let mods = modifier_lookup(m, owner)?;
    if mods != 0 && immunity_check(m, mods, 0x65)? {
        return multi_targets(m, mods);
    }
    let bits = m.i32(combat, 0x2ac, "combat+0x2ac alt bits")? as u32;
    let alt = if bits == 0 {
        false
    } else {
        let level = m.ptr(owner, 8, "obj+0x8 level")?;
        bits >> (level_index(m, level)? & 31) & 1 != 0
    };
    let data = m.ptr(combat, 0x18, "combat+0x18 data")?;
    Ok(m.u8(data, if alt { 0xd9 } else { 0xd3 }, "data MultiTargets")? != 0)
}

/// The writes of one find-target result: its setTarget, the duel arm's foe setTarget, the master clear.
pub fn apply(m: &mut impl StepCalls, combat: Ptr, slot: u32, ft: &FindTarget) -> R<()> {
    if let Some(t) = ft.set {
        set_target(m, combat, t, slot)?;
    }
    if let Some((foe, owner)) = ft.foe {
        set_target(m, foe, owner, 0)?;
    }
    if ft.master_cleared {
        set_ptr(m, combat, 0x498, 0, "+0x498 master")?;
    }
    Ok(())
}
