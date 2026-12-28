//! A child released from a bunker or trap picks its first target before it is added, so with GlobalID and random seed
//! still 0.
use super::mem::{Mem, Ptr, R};
use super::step::{StepCalls, combat_step};

/// Runs `f` with character `ch`'s +0x30 / +0x114 at 0, as before the add, then restores them.
pub fn before_add<M: Mem, T>(c: &mut M, ch: Ptr, f: impl FnOnce(&mut M) -> R<T>) -> R<T> {
    let (gid, seed) = (c.i32(ch, 0x30, "char+0x30 gid")?, c.i32(ch, 0x114, "char+0x114 seed")?);
    c.set_i32(ch, 0x30, 0, "char+0x30 gid (before the add)")?;
    c.set_i32(ch, 0x114, 0, "char+0x114 seed (before the add)")?;
    let out = f(c)?;
    c.set_i32(ch, 0x30, gid, "no char+0x30 gid word")?;
    c.set_i32(ch, 0x114, seed, "no char+0x114 seed word")?;
    Ok(out)
}

pub fn unborn_pick(c: &mut impl StepCalls, combat: Ptr) -> R<()> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    before_add(c, owner, |c| combat_step(c, combat, true))
}
