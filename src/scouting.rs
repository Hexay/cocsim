//! Tests for the scouting phase: the battle timer still has more than the attack length left.
use super::mem::{Mem, Ptr, R};

pub trait ScoutCalls: Mem {
    /// `[level+0x48]` vt+0xb8 (G: the home avatar is a client avatar).
    fn home_vt_b8(&mut self, level: Ptr) -> R<bool>;
    fn npc_seconds(&mut self, level: Ptr) -> R<i32>;
}

fn attacking(state: i32) -> bool {
    state == 2 || state == 5
}

/// Seconds left on a timer, rounded up. 0 when it has run out.
pub(super) fn timer_seconds(c: &mut impl Mem, timer: Ptr, level: Ptr) -> R<i32> {
    let end = c.i32(timer, 0, "battle timer+0 end")? as i64;
    let now = c.i32(level, 0x60, "level+0x60 sub-step")? as i64 + c.i32(timer, 8, "battle timer+8 offset")? as i64;
    let d = end - now;
    Ok(if d < 1 { 0 } else { ((d * 16 + 999) / 1000) as i32 })
}

/// Seconds left of an unfinished attack, at least 1, and 0 otherwise.
fn seconds_left(c: &mut impl ScoutCalls, gm: Ptr, level: Ptr) -> R<i32> {
    if !attacking(c.i32(gm, 0, "game mode state")?) || c.u8(gm, 0xc, "game mode+0xc ended")? != 0 {
        return Ok(0);
    }
    if c.u8(level, 0x483, "level+0x483")? != 0 {
        return Ok(1);
    }
    if c.i32(gm, 0x64, "game mode+0x64 over countdown")? >= 0 {
        return c.i32(gm, 0x68, "game mode+0x68");
    }
    let timer = c.ptr(gm, 0x50, "game mode+0x50 battle timer")?;
    let s = if timer == 0 { c.npc_seconds(level)? } else { timer_seconds(c, timer, level)? };
    Ok(s.max(1))
}

pub fn scouting(c: &mut impl ScoutCalls, gm: Ptr) -> R<bool> {
    let level = c.ptr(gm, 0x18, "game mode+0x18 level")?;
    let left = seconds_left(c, gm, level)?;
    let npc_tail = |c: &mut _| -> R<bool> {
        let x = ScoutCalls::npc_seconds(c, level)?;
        Ok(x >= 1 && left == x)
    };
    if !attacking(c.i32(gm, 0, "game mode state")?) {
        return npc_tail(c);
    }
    let village = c.i32(level, 0x490, "level+0x490 village")?;
    let length = c.global_i32(if village == 1 { 0x1f8 } else { 0x1f4 })?;
    if c.u8(level, 0x5b8, "level+0x5b8 all traps disarmed")? != 0 {
        return Ok(length < left);
    }
    if length >= left && !npc_tail(c)? {
        return Ok(false);
    }
    if c.home_vt_b8(level)? { Ok(length < left) } else { npc_tail(c) }
}
