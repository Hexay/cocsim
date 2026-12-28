//! The rest of a live combat tick after its countdowns: group pruning, attacks, summons, boost timers and surfacing.
//! The secondary attack is not implemented.
use super::ability::{fixed_targeting, immunity_check};
use super::attack_block::attack_block;
use super::group_prune::group_prune;
use super::mem::{Mem, Ptr, R, missing};
use super::attack_range::attack_in_range;
use super::object::{hp_0_test, modifier_lookup, movement_getter};
use super::range::in_range;
use super::step::{GOAL, LOCK, TARGET, set_u8};
use super::tick_calls::TickCalls;

/// The tail; `Some(reason)` when a stage stopped on a missing input (the stages before it keep their writes).
pub fn tail(c: &mut impl TickCalls, combat: Ptr, dt: i32, dtc: i32, alt: bool) -> Option<String> {
    let mut r = c.stage(|c| group_prune(c, combat));
    if r.is_ok() {
        r = c.stage(|c| attack_block(c, combat, dt, dtc, alt));
    }
    if r.is_ok() {
        r = c.stage(|c| summon(c, combat, dtc));
    }
    if r.is_ok() {
        r = c.stage(|c| secondary(c, combat));
    }
    // its counters have no other writer in the tick: it runs past a stopped stage
    let b = c.stage(|c| boost_countdowns(c, combat));
    if r.is_ok() {
        r = b;
    }
    if r.is_ok() {
        r = c.stage(|c| surfacing(c, combat));
    }
    r.err().map(|m| m.0)
}

/// (timer, value) pairs. The value clears when its timer reaches 0.
pub fn boost_countdowns(c: &mut impl Mem, combat: Ptr) -> R<()> {
    for (t, v) in [(0x244, 0x250), (0x248, 0x254), (0x24c, 0x258), (0x25c, 0x260), (0x3ec, 0x3e8), (0x3e4, 0x3e0)] {
        let n = c.i32(combat, t, "boost timer")?.wrapping_sub(1);
        if n >= 0 {
            c.set_i32(combat, t, n, "boost timer")?;
            if n == 0 {
                c.set_i32(combat, v, 0, "boost value")?;
            }
        }
    }
    Ok(())
}

/// A timed summon drops the current target and holds the unit while the summon runs.
fn summon(c: &mut impl TickCalls, combat: Ptr, dtc: i32) -> R<()> {
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    if c.u8(data, 0x1a0, "data+0x1a0 ConsumeDebrisOnSummon")? != 0 {
        return debris_summon(c, combat, data, dtc);
    }
    if c.ptr(data, 0x170, "data+0x170 SummonTroop")? == 0 || c.u8(data, 0x105, "data+0x105 SpawnOnAttack")? != 0 {
        return Ok(());
    }
    let a = c.i32(combat, 0x194, "combat+0x194 summon cooldown")?.wrapping_sub(dtc);
    let b = c.i32(combat, 0x198, "combat+0x198 summon hold")?.wrapping_sub(dtc);
    c.set_i32(combat, 0x194, a.max(0), "+0x194 summon cooldown")?;
    c.set_i32(combat, 0x198, b.max(0), "+0x198 summon hold")?;
    set_u8(c, combat, 0x281, (b > 0) as u8, "+0x281 summoning")?;
    if b > 0 || a > 0 || c.ptr(combat, TARGET, "target")? == 0 {
        return Ok(());
    }
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    if owner == 0 || c.i32(owner, 0x164, "char+0x164 live summons")? >= c.i32(data, 0x184, "data+0x184")? {
        return Ok(());
    }
    let cap = c.i32(data, 0x188, "data+0x188 SummonLifetimeLimit")?;
    if cap >= 1 && c.i32(combat, 0x19c, "combat+0x19c summons")? >= cap {
        return Ok(());
    }
    c.summon_troop(combat, owner)?;
    c.write(combat + TARGET, 8, 0, "target (summon)")?;
    c.write(combat + GOAL, 8, 0, "goal")?;
    let hold = c.i32(data, 0x180, "data+0x180 SummonTime")?;
    let cd = c.i32(data, 0x17c, "data+0x17c SummonCooldown")?;
    set_u8(c, combat, 0x281, 1, "+0x281 summoning")?;
    c.set_i32(combat, 0x198, hold, "+0x198 summon hold")?;
    c.set_i32(combat, 0x194, cd, "+0x194 summon cooldown")?;
    c.set_i32(combat, LOCK, hold, "pick lock (summon)")?;
    c.summon_limit(combat)
}

/// The owner under data +0x184 live summons (+0x164) and +0x188 total (+0x19c) when set.
fn summon_room(c: &mut impl TickCalls, combat: Ptr, data: Ptr) -> R<bool> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    if owner == 0 || c.i32(owner, 0x164, "char+0x164 live summons")? >= c.i32(data, 0x184, "data+0x184")? {
        return Ok(false);
    }
    let cap = c.i32(data, 0x188, "data+0x188 SummonLifetimeLimit")?;
    Ok(cap < 1 || c.i32(combat, 0x19c, "combat+0x19c summons")? < cap)
}

/// Ruin Witch summoning: it claims a destroyed building in range, holds, summons on it and consumes the debris.
fn debris_summon(c: &mut impl TickCalls, combat: Ptr, data: Ptr, dtc: i32) -> R<()> {
    let a = c.i32(combat, 0x194, "combat+0x194 summon cooldown")?;
    if c.u8(combat, 0x282, "combat+0x282 summon hold")? == 0 {
        c.set_i32(combat, 0x194, a.wrapping_sub(dtc).max(0), "+0x194 summon cooldown")?;
        let t = c.ptr(combat, TARGET, "target")?;
        if a.wrapping_sub(dtc) > 0 || t == 0 || c.get_type(t)? != 0 || hp_0_test(c, t)? || !attack_in_range(c, combat, t)?
            || c.u8(t, 0x241, "building+0x241 consumed")? != 0 || !summon_room(c, combat, data)? {
            return Ok(());
        }
        c.write(combat + 0x288, 8, t, "+0x288 debris")?;
        set_u8(c, combat, 0x281, 0, "+0x281 summoning")?;
        set_u8(c, combat, 0x282, 1, "+0x282 summon hold")?;
        let hold = c.i32(data, 0x180, "data+0x180 SummonTime")?;
        return c.set_i32(combat, 0x198, hold, "+0x198 summon hold");
    }
    let b = c.i32(combat, 0x198, "combat+0x198 summon hold")?.wrapping_sub(dtc);
    c.set_i32(combat, 0x194, a.wrapping_sub(dtc).max(0), "+0x194 summon cooldown")?;
    c.set_i32(combat, 0x198, b.max(0), "+0x198 summon hold")?;
    let deb = c.ptr(combat, 0x288, "combat+0x288 debris")?;
    if deb == 0 {
        return if b < 1 { end_hold(c, combat) } else { Ok(()) };
    }
    if c.u8(deb, 0x241, "building+0x241 consumed")? != 0 {
        c.write(combat + 0x288, 8, 0, "+0x288 debris")?;
        set_u8(c, combat, 0x281, 0, "+0x281 summoning")?;
        set_u8(c, combat, 0x282, 0, "+0x282 summon hold")?;
        return c.set_i32(combat, 0x198, 0, "+0x198 summon hold");
    }
    set_u8(c, combat, 0x281, 0, "+0x281 summoning")?;
    c.write(combat + TARGET, 8, deb, "target (debris)")?;
    if b >= 1 {
        return Ok(());
    }
    if summon_room(c, combat, data)? {
        let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
        c.summon_troop(combat, owner)?;
        c.consume_debris(deb)?;
        let cd = c.i32(data, 0x17c, "data+0x17c SummonCooldown")?;
        c.set_i32(combat, 0x194, cd, "+0x194 summon cooldown")?;
    }
    let next = c.i32(data, 0x1a4, "data+0x1a4 debris hold")?;
    c.write(combat + 0x288, 8, 0, "+0x288 debris")?;
    c.write(combat + TARGET, 8, 0, "target (summon)")?;
    c.write(combat + GOAL, 8, 0, "goal")?;
    if next < 1 {
        return end_hold(c, combat);
    }
    c.set_i32(combat, 0x198, next, "+0x198 summon hold")?;
    set_u8(c, combat, 0x281, 1, "+0x281 summoning")
}

fn end_hold(c: &mut impl TickCalls, combat: Ptr) -> R<()> {
    c.write(combat + TARGET, 8, 0, "target (summon)")?;
    c.write(combat + GOAL, 8, 0, "goal")?;
    set_u8(c, combat, 0x281, 0, "+0x281 summoning")?;
    set_u8(c, combat, 0x282, 0, "+0x282 summon hold")?;
    c.set_i32(combat, LOCK, 0, "pick lock (summon)")?;
    c.summon_limit(combat)
}

/// Only units with fixed targeting run the secondary attack.
fn secondary(c: &mut impl TickCalls, combat: Ptr) -> R<()> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let mods = modifier_lookup(c, owner)?;
    if mods != 0 && fixed_targeting(c, mods)? {
        return missing("unsupported secondary attack (FixedTargeting)");
    }
    Ok(())
}

/// A hidden unit surfaces once it is still, free to act and has its target in reach.
fn surfacing(c: &mut impl TickCalls, combat: Ptr) -> R<()> {
    let h = c.i32(combat, 0x278, "combat+0x278 hide countdown")?.wrapping_sub(1);
    if h < 0 {
        return Ok(());
    }
    c.set_i32(combat, 0x278, h, "+0x278 hide countdown")?;
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let mov = movement_getter(c, owner)?;
    let mods = modifier_lookup(c, owner)?;
    if mov == 0 || c.i32(mov, 0x18 + 0x84, "mov+0x9c path count")? != 0 {
        return Ok(());
    }
    let t = c.ptr(combat, TARGET, "target")?;
    if t == 0 || !in_range(c, combat, t, 100)? {
        return Ok(());
    }
    let ability = mods != 0 && immunity_check(c, mods, 0x3c)?;
    if c.u8(owner, 0x194, "char+0x194 held")? != 0 && c.u8(owner, 0x195, "char+0x195")? == 0 {
        return Ok(());
    }
    if ability || c.i32(owner, 0x148, "char+0x148")? != 0 {
        return Ok(());
    }
    c.set_i32(combat, 0x278, 0, "+0x278 hide countdown")?;
    set_u8(c, combat, 0x27c, 0, "+0x27c hidden")?;
    if mods != 0 {
        c.becoming_targetable(mods)?;
    }
    Ok(())
}
