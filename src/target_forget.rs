//! Makes a combat component let go of an object that is being freed or that dashes away: targets, candidate and group
//! lists, chain lists, master and forced target.
use super::ability::immunity_check;
use super::mem::{Mem, Ptr, R};
use super::object::modifier_lookup;
use super::tick_calls::TickCalls;

const SLOTS: u64 = 0x24;
const TARGET: u64 = 0x28;
const GOAL: u64 = 0x78;
const WIND: u64 = 0x118;
const COOL: u64 = 0x140;
const BURST: u64 = 0x168;
const KILL_COOL: u64 = 0x1f8;
pub const CANDIDATES: u64 = 0x220;
pub const GROUP: u64 = 0x380;

pub trait ForgetCalls: TickCalls {
    /// An object list of the combat at `base` (data +0, count +0xc).
    fn object_list(&mut self, combat: Ptr, base: u64) -> R<Vec<Ptr>>;
    fn set_object_list(&mut self, combat: Ptr, base: u64, items: &[Ptr]) -> R<()>;
    /// The list at `base` without `obj` (order kept), when it holds it.
    fn list_drop(&mut self, combat: Ptr, base: u64, obj: Ptr) -> R<()>;
    /// Nulls `obj` in every chain hop list.
    fn hop_lists_forget(&mut self, combat: Ptr, obj: Ptr) -> R<()>;
}

/// The kill-delay override of an active ability 0x60 (TickCalls `kill_cooldown_override`).
pub trait KillDelay: Mem {
    fn kill_delay_override(&mut self, mods: Ptr) -> R<i32>;
}

impl<T: TickCalls> KillDelay for T {
    fn kill_delay_override(&mut self, mods: Ptr) -> R<i32> {
        self.kill_cooldown_override(mods)
    }
}

pub fn forget(c: &mut impl ForgetCalls, combat: Ptr, obj: Ptr) -> R<()> {
    forget_slots(c, combat, obj)?;
    for base in [CANDIDATES, GROUP] {
        if c.i32(combat, base + 0xc, "combat list count")? < 1 {
            continue;
        }
        c.list_drop(combat, base, obj)?;
    }
    group_and_summon(c, combat, obj)?;
    if c.i32(combat, 0x490, "combat+0x490 hop list count")? >= 1 {
        c.hop_lists_forget(combat, obj)?;
    }
    master_and_forced(c, combat, obj)
}

/// Forgets only the target fields, for when a list cannot be read.
pub fn forget_targets(c: &mut impl KillDelay, combat: Ptr, obj: Ptr) -> R<()> {
    forget_slots(c, combat, obj)?;
    group_and_summon(c, combat, obj)?;
    master_and_forced(c, combat, obj)
}

/// The slot targets and the goal, with their wind / burst / kill-delay words.
fn forget_slots(c: &mut impl KillDelay, combat: Ptr, obj: Ptr) -> R<()> {
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let goal = c.ptr(combat, GOAL, "combat+0x78 goal")?;
    let mut hit = false;
    let mut i = 0u64;
    while (i as i32) < c.i32(combat, SLOTS, "combat+0x24 slots")? {
        if c.ptr(combat + 8 * i, TARGET, "slot target")? == obj || goal == obj {
            let s = combat + 4 * i;
            c.write(combat + 8 * i + TARGET, 8, 0, "no +0x28 target word (target forget)")?;
            c.set_i32(s, WIND, 0, "+0x118 wind")?;
            if c.i32(s, BURST, "combat+0x168 burst")? != 0 {
                let cd = c.i32(data, 0x20, "data+0x20 cooldown")?;
                c.set_i32(s, COOL, cd, "+0x140 cooldown")?;
            }
            c.set_i32(s, BURST, 0, "+0x168 burst")?;
            hit = true;
        }
        i += 1;
    }
    if hit {
        c.write(combat + GOAL, 8, 0, "no +0x78 goal word (target forget)")?;
        let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
        let mods = modifier_lookup(c, owner)?;
        let kc = if mods != 0 && immunity_check(c, mods, 0x60)? {
            c.kill_delay_override(mods)?
        } else {
            c.i32(data, 0x268, "data+0x268 TargetKilledCooldownTimer")?
        };
        if kc >= 1 {
            c.set_i32(combat, KILL_COOL, kc, "no +0x1f8 kill delay word (target forget)")?;
        }
    }
    Ok(())
}

/// +0x338 group target, +0x288 summon.
fn group_and_summon(c: &mut impl Mem, combat: Ptr, obj: Ptr) -> R<()> {
    if c.ptr(combat, 0x338, "combat+0x338 group target")? == obj {
        c.write(combat + 0x338, 8, 0, "no +0x338 group target word (target forget)")?;
    }
    if c.ptr(combat, 0x288, "combat+0x288 summon")? == obj {
        c.write(combat + 0x288, 8, 0, "no +0x288 summon word (target forget)")?;
        c.write(combat + 0x281, 2, 0, "no +0x281 summoning word (target forget)")?;
        c.set_i32(combat, 0x198, 0, "no +0x198 word (target forget)")?;
    }
    Ok(())
}

/// +0x498 master, +0x4b0 forced target.
fn master_and_forced(c: &mut impl Mem, combat: Ptr, obj: Ptr) -> R<()> {
    if c.ptr(combat, 0x498, "combat+0x498 master")? == obj {
        c.write(combat + 0x498, 8, 0, "no +0x498 master word (target forget)")?;
    }
    if c.ptr(combat, 0x4b0, "combat+0x4b0 forced")? == obj {
        c.write(combat + 0x4b0, 8, 0, "no +0x4b0 forced target word (target forget)")?;
    }
    Ok(())
}
