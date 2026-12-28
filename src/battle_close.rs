//! What ending a battle changes in the simulation: the battle log time, hero ability commands and active boosts.
use super::ability::immunity_check;
use super::hero_death::boosts_clear;
use super::mem::{Mem, Ptr, R, missing};
use super::object::modifier_lookup;

/// globals ATTACK_LENGTH_SEC (+0x1f4; +0x1f8 for village 1).
const ATTACK_LENGTH: u64 = 0x1f4;

/// Seconds remaining rounded up, 0 once time has run out. Ticks are 16 ms.
pub fn seconds_left(end: i32, tick: i32, offset: i32) -> i32 {
    let d = i64::from(end) - (i64::from(tick) + i64::from(offset));
    if d < 1 { 0 } else { ((d * 16 + 999) / 1000) as i32 }
}

/// Elapsed battle time in seconds. NPC avatars with their own battle length are not handled.
pub fn battle_time(c: &mut impl Mem, gm: Ptr, level: Ptr, frame: i32) -> R<i32> {
    let timer = c.ptr(gm, 0x50, "game mode+0x50 battle timer")?;
    if timer == 0 {
        return Ok((i64::from(frame) * 16 / 1000) as i32);
    }
    let length = c.global_i32(ATTACK_LENGTH)?;
    let state = c.i32(gm, 0, "game mode state")?;
    let left = if (state == 5 || state == 2) && c.u8(gm, 0xc, "game mode+0xc ended")? == 0 {
        if c.u8(level, 0x483, "level+0x483")? != 0 {
            1
        } else if c.i32(gm, 0x64, "game mode+0x64")? < 0 {
            let end = c.i32(timer, 0, "battle timer+0 end")?;
            let off = c.i32(timer, 8, "battle timer+8 offset")?;
            seconds_left(end, frame, off)
        } else {
            c.i32(gm, 0x68, "game mode+0x68")?
        }
    } else {
        0
    };
    Ok((length - left).max(0))
}

pub fn log_time(c: &mut impl Mem, log: Ptr, secs: i32) -> R<()> {
    c.set_i32(log, 0x1fc, secs, "battle log+0x1fc battle time")?;
    c.write(log + 0x1e2, 1, 1, "battle log+0x1e2 ended")
}

/// Resets increasing damage and ends boosts when the battle closes.
pub fn combat_close(c: &mut impl Mem, combat: Ptr) -> R<()> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let mods = modifier_lookup(c, owner)?;
    if mods != 0 && immunity_check(c, mods, 0x13)? {
        return missing("unsupported IncreasingDamage override (battle end)");
    }
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    if c.u8(data, 0xd0, "data+0xd0 IncreasingDamage")? != 0 && c.ptr(combat, 0xa0, "combat+0xa0")? != 0 {
        c.write(combat + 0xa0, 8, 0, "no combat+0xa0 word")?;
    }
    boosts_clear(c, combat)
}
