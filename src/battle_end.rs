//! The battle timer and the per-object tests that decide whether a battle may end.
use super::dead_removal::held;
use super::mem::{Mem, Ptr, R};
use super::modifier_ctor::MODIFIER;
use super::object::hitpoint_getter;
use super::scouting::{ScoutCalls, scouting, timer_seconds};

/// A column derived per level of which units can still fight: bit 0 without abilities or graveyard units, bit 1 with
/// them.
pub const FIGHTS: u64 = 0x10e00;
/// CharacterData +0x19c DieDamageDelay
const DIE_DELAY: u64 = 0x19c;
/// ability row +0xe0 bit 0x2b SpawnedTroop
const SPAWNED_TROOP: u64 = 0x2b;

/// The first deployment during scouting restarts the battle timer and records the preparation time used.
pub fn first_deploy(c: &mut impl ScoutCalls, gm: Ptr) -> R<bool> {
    if !scouting(c, gm)? {
        return Ok(false);
    }
    let level = c.ptr(gm, 0x18, "game mode+0x18 level")?;
    let timer = c.ptr(gm, 0x50, "game mode+0x50 battle timer")?;
    let log = c.ptr(level, 0x40, "level+0x40 battle log")?;
    let (length, prep) = (c.global_i32(0x1f4)?, c.global_i32(0x1fc)?);
    let ahead = timer_seconds(c, timer, level)? - length;
    c.set_i32(log, 0x204, prep - ahead, "battle log+0x204 preparation s")?;
    if ahead > 0 {
        let now = c.i32(level, 0x60, "level+0x60 sub-step")?;
        c.set_i32(timer, 0, now + ((length as i64 * 1000) >> 4) as i32, "battle timer+0 end")?;
        c.set_i32(timer, 4, -1, "battle timer+4")?;
        c.set_i32(timer, 8, 0, "battle timer+8 offset")?;
    }
    Ok(true)
}

/// A living attacker that can fight counts, as does a dead one with death damage, a revive or a death spawn still to
/// come.
pub fn attacker_counts(c: &mut impl Mem, ch: Ptr, siege: bool, cc_housing: i32) -> R<bool> {
    let hp = hitpoint_getter(c, ch)?;
    if hp == 0 || c.i32(hp, 0x14, "hp+0x14 team")? != 0 {
        return Ok(false);
    }
    let alive = c.i32(hp, 0x20, "hp+0x20 hp")? > 0;
    if !alive && !dead_counts(c, ch)? {
        return Ok(false);
    }
    let data = c.ptr(ch, 0x18, "obj+0x18 data")?;
    let lvl = c.i32(ch, 0x140, "char+0x140 level")?;
    Ok((siege && cc_housing > 0) || c.level_word(data, FIGHTS, lvl, "no can-fight flag of a character level")? & 1 != 0 || abilities_fight(c, ch)?)
}

/// Assumed: no ability changes the delay before death damage.
fn dead_counts(c: &mut impl Mem, ch: Ptr) -> R<bool> {
    let data = c.ptr(ch, 0x18, "obj+0x18 data")?;
    let delay = c.def_word(data, DIE_DELAY, "CharacterData+0x19c DieDamageDelay")? as i32;
    if c.i32(ch, 0x130, "char+0x130 dead clock")? < delay || held(c, ch)? {
        return Ok(true);
    }
    for a in abilities(c, ch)? {
        if c.u8(a, 0xce, "ability+0xce")? != 0 && spawns_left(c, a)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn abilities(c: &mut impl Mem, ch: Ptr) -> R<Vec<Ptr>> {
    let m = c.ptr(ch, 0x38 + 8 * MODIFIER, "obj+0xd0 modifier")?;
    if m == 0 || c.i32(ch, 0x34, "obj+0x34 components")? >> MODIFIER & 1 == 0 {
        return Ok(Vec::new());
    }
    c.ptr_list(m, 0x18, 0x24, "modifier abilities")
}

/// The ability releases troops and has some left.
fn spawns_left(c: &mut impl Mem, a: Ptr) -> R<bool> {
    let row = c.ptr(a, 0x18, "ability+0x18 row")?;
    let left = c.i32(row, 0x2d0, "ability row+0x2d0")? - c.i32(a, 0x130, "ability+0x130 released")?;
    let props = c.read(row + 0xe0, 8, "ability row+0xe0 properties")?;
    Ok(props >> SPAWNED_TROOP & 1 != 0 && left > 0 && c.i32(row, 0x2dc, "ability row+0x2dc")? != 0)
}

/// An ability that is active or has activations left can fight. 0 maximum activations means no limit.
fn abilities_fight(c: &mut impl Mem, ch: Ptr) -> R<bool> {
    for a in abilities(c, ch)? {
        let data = c.ptr(a, 0x10, "ability+0x10 data")?;
        let lvl = c.i32(a, 0x58, "ability+0x58 level")?;
        let max = c.level_word(data, 0x158, lvl, "SpecialAbilityData+0x158 MaxActivations")? as i32;
        let open = max == 0 || c.i32(a, 0x114, "ability+0x114 activations")? < max || c.u8(a, 0xca, "ability+0xca")? != 0;
        if open && c.level_word(data, FIGHTS, lvl, "no can-fight flag of an ability level")? != 0 {
            return Ok(true);
        }
    }
    Ok(false)
}

/// A graveyard spell with units still to spawn counts, as does a spell that deals damage.
pub fn spell_counts(c: &mut impl Mem, s: Ptr) -> R<bool> {
    if c.u8(s, 0x15e, "spell+0x15e ended")? != 0 || c.i32(s, 0x150, "spell+0x150")? != 0 {
        return Ok(false);
    }
    let data = c.ptr(s, 0x18, "obj+0x18 data")?;
    let lvl = c.i32(s, 0x130, "spell+0x130 level")?;
    let room = c.level_word(data, 0x420, lvl, "SpellData+0x420 GraveyardHousing")? as i32;
    let unit = c.level_word(data, 0x438, 0, "SpellData+0x438 GraveyardUnitHousing")? as i32 * 100;
    if room > 0 && unit > 0 {
        let [dead, a, b, d] = [0x1c0, 0x1c4, 0x1c8, 0x1cc].map(|o| c.i32(s, o, "spell graveyard housing"));
        let (dead, a, b, d) = (dead?, a? + unit, b?, d?);
        if (a <= dead || d + unit <= b) && a + d <= room * 100 {
            return Ok(true);
        }
    }
    Ok(c.level_word(data, FIGHTS, lvl, "no can-fight flag of a spell level")? & 1 != 0)
}

/// Whether the timer ran out after sub-step `m`.
pub fn time_out(c: &mut impl Mem, gm: Ptr, m: u32) -> R<bool> {
    let timer = c.ptr(gm, 0x50, "game mode+0x50 battle timer")?;
    let end = c.i32(timer, 0, "battle timer+0 end")? - c.i32(timer, 8, "battle timer+8 offset")?;
    Ok(end < m as i32)
}
