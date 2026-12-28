//! Auras a character carries move with it at the end of its sub-step.
use super::gear_auras::members;
use super::hit_spell::HitSpellCalls;
use super::mem::{Mem, Ptr, R};

/// +0x1b0 and +0x1c8.
pub fn carry_aura_slots(c: &mut impl Mem, ch: Ptr) -> R<()> {
    for off in [0x1b0, 0x1c8] {
        let a = c.ptr(ch, off, "char+0x1b0 / +0x1c8 aura")?;
        set(c, ch, a)?;
    }
    Ok(())
}

/// The +0x1b8 list, last first.
pub fn carry_gear_auras(c: &mut (impl Mem + HitSpellCalls), ch: Ptr) -> R<()> {
    for a in members(c, ch, |c, ab| c.aura_pending(ab))?.into_iter().rev() {
        set(c, ch, a)?;
    }
    Ok(())
}

fn set(c: &mut impl Mem, ch: Ptr, a: Ptr) -> R<()> {
    if a == 0 {
        return Ok(());
    }
    let (x, y) = (c.i32(ch, 0x20, "char+0x20 x")?, c.i32(ch, 0x24, "char+0x24 y")?);
    c.set_i32(a, 0x20, x.wrapping_add(0x100), "spell+0x20 x")?;
    c.set_i32(a, 0x24, y.wrapping_add(0x100), "spell+0x24 y")
}
