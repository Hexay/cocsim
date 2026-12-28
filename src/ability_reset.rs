//! Resets abilities when their owner changes or loses its target.
use super::ability_arrow::ArrowCalls;
use super::ability_update::update;
use super::mem::{Mem, Ptr, R};

pub fn abilities_reset(c: &mut impl ArrowCalls, mods: Ptr) -> R<()> {
    for ab in c.ptr_list(mods, 0x18, 0x24, "abilities+0x18 list")? {
        reset_words(c, ab)?;
        update(c, ab)?;
    }
    Ok(())
}

pub fn reset_words(c: &mut impl Mem, ab: Ptr) -> R<()> {
    c.write(ab + 0x30, 8, 0, "ability+0x30 target at activation")?;
    let clock = c.i32(ab, 0xf0, "ability+0xf0 clock")?;
    c.set_i32(ab, 0xec, clock, "ability+0xec target change")
}
