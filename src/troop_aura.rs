//! The aura some troops carry, such as the Electro Titan, Root Rider and Grand Warden.
use super::ability_arrow::ArrowCalls;
use super::ability_spell::{cast_at, held_words};
use super::char_ctor::clevel;
use super::hit_spell::After;
use super::mem::{Mem, Ptr, R};
use super::object::{hitpoint_getter, hp_0_test};

/// CharacterData per-level pseudo columns for the aura spell's GlobalID and level.
const AURA_GID: u64 = 0x2b8;
const AURA_LEVEL: u64 = 0x2c0;

/// The GlobalID of `ch`'s AuraSpell at its level, 0 for none.
pub fn aura_gid(c: &mut impl Mem, ch: Ptr) -> R<u32> {
    let data = c.ptr(ch, 0x18, "char+0x18 data")?;
    let lvl = c.i32(ch, 0x140, "char+0x140 level")?;
    Ok(clevel(c, data, AURA_GID, lvl, "CharacterData +0x2b8 AuraSpell")? as u32)
}

/// After the tick's deploy timers of a live `ch`: an aura that ended (+0x15e) or whose bearer waits again is dropped
/// (freed by the driver, free_objects.rs `free_dropped`); a bearer past both timers without one casts `gid`.
pub fn troop_aura(c: &mut impl ArrowCalls, ch: Ptr, gid: u32) -> R<()> {
    if !hp_0_test(c, ch)? || hitpoint_getter(c, ch)? == 0 {
        return Ok(());
    }
    let ready = c.i32(ch, 0x144, "char+0x144 deploy delay")? < 1 && c.i32(ch, 0x148, "char+0x148 spawn idle")? < 1;
    let held = c.ptr(ch, 0x1b0, "char+0x1b0 aura")?;
    if held != 0 {
        if ready && c.u8(held, 0x15e, "spell+0x15e ended")? == 0 {
            return Ok(());
        }
        c.write(ch + 0x1b0, 8, 0, "char+0x1b0 aura")?;
    }
    if !ready {
        return Ok(());
    }
    let (data, lvl) = (c.ptr(ch, 0x18, "char+0x18 data")?, c.i32(ch, 0x140, "char+0x140 level")?);
    let sd = c.spell_data(gid);
    let slvl = clevel(c, data, AURA_LEVEL, lvl, "CharacterData +0x2c0 AuraSpellLevel")? as i32;
    let words = held_words(c, ch, sd, slvl)?;
    let at = (c.i32(ch, 0x20, "char+0x20 x")?, c.i32(ch, 0x24, "char+0x24 y")?);
    let cast = cast_at(c, ch, sd, slvl, at, words, After::TroopAura(ch))?;
    c.cast_hit_spell(cast)
}
