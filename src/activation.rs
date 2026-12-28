//! Wakes a hidden-until-triggered combat (Town Hall weapon) by destruction percentage, damage taken or time since
//! deployment.
use super::mem::{Mem, Ptr, R, missing};
use super::object::hitpoint_getter;
use super::step::set_u8;
use super::tick_calls::TickCalls;

const ACTIVE: u64 = 0x27e;
const TICKS: u64 = 0x4c8;

fn deployed(m: &mut impl Mem, log: Ptr) -> R<bool> {
    for off in [0x3c, 0x4c, 0x8c, 0x9c] {
        if m.i32(log, off, "battle log deploy counter")? >= 1 {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Returns true when the combat woke this tick.
pub fn activation(c: &mut impl TickCalls, combat: Ptr) -> R<bool> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let level = c.ptr(owner, 8, "obj+0x8 level")?;
    let log = c.ptr(level, 0x40, "level+0x40 battle log")?;
    if c.i32(log, 0x1f8, "battle log+0x1f8 destruction %")? > c.global_i32(0x238)? {
        return wake(c, combat, owner, data, level, log);
    }
    let hp = hitpoint_getter(c, owner)?;
    let on_damage = c.i32(data, 0x204, "data+0x204 ActivateCombatOnDamageTaken")?;
    if on_damage >= 1 {
        if hp == 0 || c.i32(hp, 0x100, "hitpoint+0x100 damage taken")? >= on_damage {
            return wake(c, combat, owner, data, level, log);
        }
        return set_u8(c, combat, ACTIVE, 0, "+0x27e active").map(|_| false);
    }
    let secs = c.i32(data, 0x210, "data+0x210 ActivateAfterSeconds")?;
    if secs >= 1 && hp != 0 && c.i32(hp, 0x14, "hitpoint+0x14 team")? == 1 {
        let on = c.i32(combat, TICKS, "combat+0x4c8 ticks")? >= secs.wrapping_mul(15);
        set_u8(c, combat, ACTIVE, on as u8, "+0x27e active")?;
        if deployed(c, log)? {
            let n = c.i32(combat, TICKS, "combat+0x4c8 ticks")?.wrapping_add(1);
            c.set_i32(combat, TICKS, n, "+0x4c8 ticks")?;
        }
        return if on { wake(c, combat, owner, data, level, log) } else { Ok(false) };
    }
    if c.i32(data, 0x214, "data+0x214 ActivateCombatOnEnemyInRange")? >= 1 {
        return missing("unsupported enemy in range test (activation)");
    }
    wake(c, combat, owner, data, level, log)
}

/// Starts the activation delay and makes attackers in range pick targets again.
fn wake(c: &mut impl TickCalls, combat: Ptr, owner: Ptr, data: Ptr, level: Ptr, log: Ptr) -> R<bool> {
    // This level flag is not available and reads as clear.
    if c.u8(level, 0x5b8, "level+0x5b8").unwrap_or(0) != 0 {
        let i = c.i32(level, 0x490, "level+0x490 village")? as u64;
        let list = c.ptr(level, 0x68 + 8 * i, "level team list")?;
        if c.i32(list, 0x1b4, "team list+0x1b4")? > 0 {
            let arr = c.ptr(list, 0x1a8, "team list+0x1a8")?;
            if c.ptr(arr, 0, "team list[0]")? == owner {
                return set_u8(c, combat, ACTIVE, 0, "+0x27e active").map(|_| false);
            }
        }
    }
    set_u8(c, combat, ACTIVE, 1, "+0x27e active")?;
    let full = c.i32(data, 0x208, "data+0x208 CombatActivationDelay")?;
    let delay = if c.u8(data, 0x20c, "data+0x20c")? == 0 {
        full
    } else if log == 0 || c.i32(log, 0x200, "battle log+0x200")? == -1 {
        0
    } else {
        let since = c.i32(level, 0x248, "level+0x248")?.wrapping_mul(16).wrapping_sub(c.i32(log, 0x200, "battle log+0x200")?);
        since.min(full)
    };
    c.set_i32(combat, 0x478, delay, "+0x478 activation delay")?;
    c.forced_re_pick(combat)?;
    Ok(true)
}
