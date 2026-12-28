//! Small helpers read by the combat step.
use super::super::mem::{Mem, Ptr, R};
use super::super::object::hitpoint_getter;
use super::super::vt;
use super::StepCalls;

/// A 31-bit xorshift of the object's seed plus `n`.
pub fn hash(m: &mut impl Mem, obj: Ptr, n: i32) -> R<i32> {
    let mut w = m.i32(obj, 0x114, "obj+0x114 hash seed")?.wrapping_add(n);
    if w == 0 {
        w = -1;
    }
    w ^= w << 14;
    w ^= w >> 16;
    w ^= w << 5;
    Ok(w & 0x7fff_ffff)
}

/// Static KillSwitches settings, served as globals at this base plus their offset.
pub const KILL_SWITCHES: u64 = 0x10000;

pub fn kill_switch(m: &mut impl Mem, off: u64) -> R<i32> {
    m.global_i32(KILL_SWITCHES + off)
}

/// True for a character with `MergeToCharacter` set.
pub fn re_evaluate(m: &mut impl Mem, data: Ptr) -> R<bool> {
    let cdata = m.ptr(data, 0, "data+0 parent data")?;
    if vt::data_type(m, cdata)? != 3 {
        return Ok(false);
    }
    Ok(m.def_word(cdata, 0x428, "CharacterData+0x428 MergeToCharacter")? != 0)
}

/// On another team than the owner, with HP above 0.
pub fn enemy(m: &mut impl Mem, hp: Ptr, owner: Ptr) -> R<bool> {
    let own = hitpoint_getter(m, owner)?;
    if own == 0 {
        return Ok(false);
    }
    let other = m.i32(hp, 0x14, "hitpoint+0x14 team")? != m.i32(own, 0x14, "hitpoint+0x14 team")?;
    Ok(other && m.i32(hp, 0x20, "hitpoint+0x20 hp")? > 0)
}

pub fn duel_able(c: &mut impl StepCalls, combat: Ptr, t: Ptr) -> R<bool> {
    super::super::merge::partner(c, combat, t, |c, t| StepCalls::frozen(c, t))
}

/// A character is active once it has finished spawning. Buildings always are.
pub fn active(m: &mut impl Mem, obj: Ptr) -> R<bool> {
    if m.get_type(obj)? != 1 {
        return Ok(true);
    }
    Ok(m.i32(obj, 0x144, "char+0x144 spawn delay")? < 1 && m.i32(obj, 0x148, "char+0x148")? < 1)
}

/// `def_word` pseudo-offset: CharacterData vt+0xc0 == 3 (Siege Workshop production type).
pub const DEF_SIEGE: u64 = 0xc0_0003;

/// Only siege machine characters count.
pub fn is_siege(m: &mut impl Mem, obj: Ptr) -> R<bool> {
    if m.get_type(obj)? != 1 {
        return Ok(false);
    }
    let data = m.ptr(obj, 0x18, "obj+0x18 data")?;
    Ok(m.def_word(data, DEF_SIEGE, "CharacterData vt+0xc0 siege")? != 0)
}

/// The target of the last active ability that has one.
pub fn ability_target(m: &mut impl Mem, mods: Ptr) -> R<Ptr> {
    let mut t = 0;
    for a in m.ptr_list(mods, 0x18, 0x24, "abilities+0x18 list")? {
        if m.u8(a, 0xca, "ability+0xca active")? != 0 {
            let p = m.ptr(a, 0x20, "ability+0x20 target")?;
            if p != 0 {
                t = p;
            }
        }
    }
    Ok(t)
}

pub fn team_list(m: &mut impl Mem, combat: Ptr) -> R<Ptr> {
    let owner = m.ptr(combat, 8, "combat+0x8 owner")?;
    let level = m.ptr(owner, 8, "obj+0x8 level")?;
    let k = m.i32(level, 0x490, "level+0x490")? as i64;
    m.ptr(level + (8 * k) as u64, 0x68, "level team list")
}
