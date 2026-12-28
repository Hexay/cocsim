//! A combat component's logic-step update: target pick, countdowns, attacks, and the reset when frozen or dead.
use super::ability::{immunity_check, reflects_damage_flag, timed_num_multi_targets};
use super::activation::activation;
use super::combat_tail::{boost_countdowns, tail};
use super::mem::{Ptr, R};
use super::object::{hp_0_test, modifier_lookup};
use super::range::level_index;
use super::target_tests::disabled;
pub use super::tick_calls::TickCalls;

/// How one tick ended: returned before the pick (why), took the clear path, ran the pick and the whole tail, or ran
/// the pick and stopped in the tail on a missing input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tick {
    Idle(&'static str),
    Cleared,
    Picked,
    TailStopped(String),
}

/// Jumpers in this movement state ignore slows and freezes.
fn jump_exempt(c: &mut impl TickCalls, obj: Ptr) -> R<bool> {
    let mov = c.ptr(obj, 0x58, "obj+0x58 movement")?;
    Ok(mov != 0 && c.u8(obj, 0x34, "obj+0x34 component bits")? >> 4 & 1 != 0 && c.u8(mov, 0x19c, "mov+0x19c")? != 0)
}

/// `dt` scaled by the slow, or 0 while stunned.
pub fn dt_gate(c: &mut impl TickCalls, obj: Ptr, dt: i32) -> R<i32> {
    if c.ptr(obj, 0x108, "obj+0x108 status")? != 0 {
        let s = c.slow(obj)?;
        if s > 0 && !jump_exempt(c, obj)? {
            return Ok((100 - s).wrapping_mul(dt) / 100);
        }
    }
    if c.i32(obj, 0x118, "obj+0x118 stun")? < 1 || jump_exempt(c, obj)? {
        return Ok(dt);
    }
    Ok(0)
}

pub fn frozen(c: &mut impl TickCalls, obj: Ptr) -> R<bool> {
    if c.ptr(obj, 0x108, "obj+0x108 status")? != 0 {
        let s = c.slow(obj)?;
        if s > 99 && !jump_exempt(c, obj)? {
            return Ok(true);
        }
    }
    if c.i32(obj, 0x118, "obj+0x118 stun")? < 1 {
        return Ok(false);
    }
    let mov = c.ptr(obj, 0x58, "obj+0x58 movement")?;
    if mov != 0 && c.u8(obj, 0x34, "obj+0x34 component bits")? >> 4 & 1 != 0 {
        return Ok(c.u8(mov, 0x19c, "mov+0x19c")? == 0);
    }
    Ok(true)
}

/// The attack time step after slows and attack speed boosts.
pub fn combat_dt(c: &mut impl TickCalls, combat: Ptr) -> R<i32> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let dt = dt_gate(c, owner, 64)?;
    let a = c.i32(combat, 0x3e8, "combat+0x3e8")?.wrapping_add(100).wrapping_mul(dt);
    let b = c.i32(combat, 0x3e0, "combat+0x3e0")?.wrapping_add(c.i32(combat, 0x474, "combat+0x474")?).wrapping_add(100);
    Ok(a.wrapping_mul(b) / 10000)
}

pub fn combat_tick(c: &mut impl TickCalls, combat: Ptr) -> R<Tick> {
    if c.i32(combat, 0x490, "combat+0x490 chain hops")? >= 1 {
        c.chain_hops(combat)?;
    }
    let n = c.i32(combat, 0x4bc, "combat+0x4bc")?.wrapping_sub(1);
    if n >= 0 {
        c.set_i32(combat, 0x4bc, n, "+0x4bc")?;
    }
    if c.u8(combat, 0x27e, "combat+0x27e active")? == 0 && !activation(c, combat)? {
        return Ok(Tick::Idle("no asleep word"));
    }
    if c.i32(combat, 0x478, "combat+0x478 activation delay")? > 0 {
        return Ok(Tick::Idle("activation delay +0x478"));
    }
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let mods = modifier_lookup(c, owner)?;
    // When damage is reflected, only characters pass this check.
    if reflects_damage_flag(c, mods, data)? && (owner == 0 || c.get_type(owner)? != 1) {
        return Ok(Tick::Idle("data +0x24e, not a character"));
    }
    let level = c.ptr(owner, 8, "obj+0x8 level")?;
    let bit = 1u32 << (level_index(c, level)? & 31);
    let alt = c.i32(combat, 0x2ac, "combat+0x2ac alt bits")? as u32 & bit != 0;
    // The number of targets hit at once, 1 without multiple targets.
    let (flag, num) = if alt { (0xd9, 0xf0) } else { (0xd3, 0xec) };
    let slots = if mods != 0 && immunity_check(c, mods, 0x66)? {
        timed_num_multi_targets(c, mods)?
    } else if c.u8(data, flag, "data MultiTargets")? != 0 {
        c.i32(data, num, "data NumMultiTargets")?
    } else {
        1
    };
    c.set_i32(combat, 0x24, slots, "+0x24 slots")?;
    if !hp_0_test(c, owner)? || disabled(c, owner)? {
        return clear_path(c, combat, data, mods);
    }
    if (super::attack_volley::ammo_count(c, combat, data)? >= 1 && c.i32(combat, 0x9c, "combat+0x9c ammo")? == 0) || frozen(c, owner)? {
        return clear_path(c, combat, data, mods);
    }
    let dt = dt_gate(c, owner, 64)?;
    if c.get_type(owner)? == 0 && c.i32(data, 0x154, "data+0x154 WakeUpSpace")? >= 1 && asleep(c, combat, data, owner, dt)? {
        return Ok(Tick::Idle("no Eagle dormant word"));
    }
    c.pick(combat)?;
    let dtc = countdowns(c, combat, dt)?;
    Ok(match tail(c, combat, dt, dtc, alt) {
        None => Tick::Picked,
        Some(m) => Tick::TailStopped(m),
    })
}

/// A space-waking building sleeps until enough housing has been deployed, then finishes a wake-up delay.
fn asleep(c: &mut impl TickCalls, combat: Ptr, data: Ptr, owner: Ptr, dt: i32) -> R<bool> {
    let level = c.ptr(owner, 8, "obj+0x8 level")?;
    let mode = c.ptr(level, 0x40, "level+0x40")?;
    let mut seen = c.i32(mode, 0x220, "[level+0x40]+0x220 deployed housing")?;
    c.set_i32(combat, 0x46c, seen, "+0x46c housing seen")?;
    if c.global_i32(0x398)? < 100 && c.i32(mode, 0x8c, "[level+0x40]+0x8c")? >= 1 {
        seen = seen.wrapping_add(1);
        c.set_i32(combat, 0x46c, seen, "+0x46c housing seen")?;
    }
    if seen < c.i32(data, 0x154, "data+0x154 WakeUpSpace")? {
        return Ok(true);
    }
    // waking (old +0x46c below WakeUpSpace): owner +0x10 vt+0x30, the wake animation, left out
    let w = c.i32(combat, 0x468, "combat+0x468 wake timer")?.wrapping_sub(dt);
    c.set_i32(combat, 0x468, w.max(0), "+0x468 wake timer")?;
    Ok(w > 0)
}

/// Returns the attack time step.
fn countdowns(c: &mut impl TickCalls, combat: Ptr, dt: i32) -> R<i32> {
    let dtc = combat_dt(c, combat)?;
    let busy = c.i32(combat, 0x140, "combat+0x140 cool")? > 0 || c.u8(combat, 0x280, "combat+0x280")? != 0;
    if busy && c.i32(combat, 0x478, "combat+0x478")? <= 0 {
        let v = c.i32(combat, 0x20, "combat+0x20")?.wrapping_add(dt);
        c.set_i32(combat, 0x20, v, "+0x20 scan clock")?;
    }
    for off in [0x23c, 0x328] {
        let v = c.i32(combat, off, "combat countdown")?.wrapping_sub(dt).max(0);
        c.set_i32(combat, off, v, "countdown")?;
    }
    let n = c.i32(combat, 0x24, "combat+0x24 slots")?;
    for i in 0..n.max(0) as u64 {
        let b = combat + 4 * i;
        for (off, d) in [(0x1d0, dt), (0x1a8, dt), (0x140, dtc), (0x3f0, dtc)] {
            let v = c.i32(b, off, "slot countdown")?.wrapping_sub(d).max(0);
            c.set_i32(b, off, v, "slot countdown")?;
        }
    }
    Ok(dtc)
}

/// A frozen, dead, disabled or out-of-ammo unit clears every attack slot and picks no target.
fn clear_path(c: &mut impl TickCalls, combat: Ptr, data: Ptr, mods: Ptr) -> R<Tick> {
    let n = c.i32(combat, 0x24, "combat+0x24 slots")?;
    for i in 0..n.max(0) as u64 {
        c.write(combat + 0x28 + 8 * i, 8, 0, "target")?;
        for off in [0x118, 0x168, 0x3f0] {
            c.set_i32(combat + 4 * i, off, 0, "slot clear")?;
        }
        let kill = if mods != 0 && immunity_check(c, mods, 0x60)? {
            c.kill_cooldown_override(mods)?
        } else {
            c.i32(data, 0x268, "data+0x268 TargetKilledCooldown")?
        };
        if kill >= 1 {
            c.set_i32(combat + 4 * i, 0x1f8, kill, "kill cooldown")?;
        }
    }
    c.write(combat + 0x78, 8, 0, "goal")?;
    c.set_i32(combat, 0x38c, 0, "+0x38c group count")?;
    let v = c.i32(data, 0x14, "data+0x14")?;
    c.set_i32(combat, 0x190, v, "+0x190")?;
    c.write(combat + 0x390, 8, 0, "+0x390")?;
    c.write(combat + 0x330, 8, 0, "+0x330")?;
    c.write(combat + 0x338, 8, 0, "+0x338")?;
    boost_countdowns(c, combat)?;
    Ok(Tick::Cleared)
}
