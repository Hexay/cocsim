//! Shared targeting, a squad ability: a member takes the target of the first squad mate whose target it can attack too.
use super::find_target::smart_healer_gate;
use super::home_walk::HomeCalls;
use super::mem::{Ptr, R};
use super::object::{combat_getter, hitpoint_getter, modifier_lookup};
use super::step::{StepCalls, TARGET};
use super::target_tests::disabled;
use super::valid::valid;

const SQUAD: u64 = 0x1f0;

/// 0 when no mate offers a target.
pub fn squad_target(c: &mut (impl StepCalls + HomeCalls), combat: Ptr, squad: i32) -> R<Ptr> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    for mate in c.side_characters(owner)? {
        if mate == owner || c.i32(mate, SQUAD, "char+0x1f0 squad")? != squad || !c.vcall_118(mate)? || disabled(c, mate)? {
            continue;
        }
        let hp = hitpoint_getter(c, mate)?;
        if hp == 0 || c.i32(hp, 0x20, "hitpoint+0x20 hp")? == 0 {
            continue;
        }
        let theirs = combat_getter(c, mate)?;
        if theirs == 0 {
            continue;
        }
        let target = c.ptr(theirs, TARGET, "combat+0x28 target")?;
        if target != 0 && target != owner && !disabled(c, target)? && visible(c, combat, owner, target)?
            && c.layer_test(combat, target)? && valid(c, combat, target)? && c.char_filter(combat, target)? {
            return Ok(target);
        }
    }
    Ok(0)
}

fn visible(c: &mut impl StepCalls, combat: Ptr, owner: Ptr, target: Ptr) -> R<bool> {
    if !c.untargetable_test(target)? || smart_healer_gate(c, combat)? {
        return Ok(true);
    }
    let mods = modifier_lookup(c, owner)?;
    Ok(mods != 0 && c.sees_cloaked(mods)?)
}
