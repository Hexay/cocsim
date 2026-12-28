//! The attack part of the combat tick: preparation, ammo, volleys and each slot's wind-up, burst, cooldown and fire.
use super::ability::immunity_check;
use super::attack_range::attack_in_range;
use super::attack_volley::{ammo_count, burst, mods_of, volley, volley_shots, wind_up};
use super::mem::{Ptr, R};
use super::step::{BURST, COOL, FORGET, GOAL, KILL_COOL, LOCK, TARGET, WIND, cooldown, set_u8};
use super::tick_calls::TickCalls;

const PREPARE: u64 = 0x190;
const ATTACKED: u64 = 0x280;
const PENDING_D2: u64 = 0x3f0;

#[derive(Default)]
struct Slots {
    /// local −0x3c: a slot engaged a new target this tick (fire's third argument)
    new_target: bool,
    /// local −0x38: every slot that wound up fired; clear → no provoke clear
    all_fired: bool,
    /// local −0x94: the volley fired
    volley_fired: bool,
    volley: Option<[i32; 8]>,
}

fn no_attack(c: &mut impl TickCalls, combat: Ptr, s: Ptr) -> R<()> {
    let b = c.i32(s, BURST, "slot burst")?;
    c.set_i32(s, WIND, 0, "wind")?;
    if b != 0 {
        let cd = cooldown(c, combat)?;
        c.set_i32(s, COOL, cd, "cooldown (burst ended)")?;
    }
    c.set_i32(s, BURST, 0, "burst")
}

fn clear_positions(c: &mut impl TickCalls, combat: Ptr) -> R<()> {
    c.write(combat + 0x330, 8, u64::MAX, "+0x330")?;
    c.write(combat + 0x390, 8, u64::MAX, "+0x390")
}

/// Returns true once wound up. The wind-up does not advance during preparation or cooldown.
fn wind(c: &mut impl TickCalls, combat: Ptr, s: Ptr, st: &mut Slots, dtc: i32, alt: bool) -> R<bool> {
    let forget = c.global_i32(0x270)?;
    c.set_i32(s, FORGET, forget, "forget (engaged)")?;
    set_u8(c, combat, ATTACKED, 1, "+0x280 attacked")?;
    if c.i32(combat, PREPARE, "combat+0x190 prepare")? != 0 || c.i32(s, COOL, "slot cooldown")? != 0 {
        st.all_fired = false;
        return Ok(false);
    }
    let w = c.i32(s, WIND, "slot wind")?.wrapping_add(dtc);
    c.set_i32(s, WIND, w, "wind")?;
    if w < wind_up(c, combat, alt)? {
        st.all_fired = false;
        return Ok(false);
    }
    Ok(true)
}

/// Returns whether a burst shot is due, with its shot index.
fn burst_shot(c: &mut impl TickCalls, combat: Ptr, s: Ptr, step: i32, dtc: i32, alt: bool) -> R<(i32, i32)> {
    let wu = wind_up(c, combat, alt)?;
    c.set_i32(s, WIND, wu, "wind (burst)")?;
    let b = c.i32(s, BURST, "slot burst")?;
    let b2 = b.wrapping_add(dtc);
    c.set_i32(s, BURST, b2, "burst")?;
    Ok(((step - 1).wrapping_add(b) / step, (step - 1).wrapping_add(b2) / step))
}

/// wind = min(wind − wind-up, wind-up): the carry into the next wind-up.
fn carry(c: &mut impl TickCalls, combat: Ptr, s: Ptr, alt: bool) -> R<()> {
    let d = wind_up(c, combat, alt)?;
    let w = c.i32(s, WIND, "slot wind")?.wrapping_sub(d);
    c.set_i32(s, WIND, if w < d { w } else { d }, "wind (carry)")
}

/// Wind-up for a slot that uses target groups (Grand Warden style).
fn group_slot(c: &mut impl TickCalls, combat: Ptr, s: Ptr, i: u32, st: &mut Slots, dtc: i32, alt: bool) -> R<()> {
    if c.i32(combat, 0x38c, "combat+0x38c group count")? < 1 && c.i32(combat, BURST, "combat+0x168 burst")? < 1 {
        let w = c.i32(s, WIND, "slot wind")?;
        if w < wind_up(c, combat, alt)? {
            no_attack(c, combat, s)?;
            return clear_positions(c, combat);
        }
    }
    if !wind(c, combat, s, st, dtc, alt)? {
        return Ok(());
    }
    let (count, step) = burst(c, combat, alt)?;
    if step < 1 || count < 1 {
        c.fire(combat, i, st.new_target, alt)?;
    } else {
        let (old, new) = burst_shot(c, combat, s, step, dtc, alt)?;
        if new <= old {
            return Ok(());
        }
        c.fire(combat, i, st.new_target, alt)?;
        if new < count {
            return Ok(());
        }
    }
    let cd = cooldown(c, combat)?;
    c.set_i32(s, COOL, cd, "cooldown")?;
    c.set_i32(s, BURST, 0, "burst")?;
    carry(c, combat, s, alt)?;
    c.set_i32(combat, 0x38c, 0, "+0x38c group count")?;
    c.write(combat + 0x338, 8, 0, "+0x338 group target")?;
    clear_positions(c, combat)
}

/// Out of range with no wind-up left ends the burst. With an out-of-range reset, a slot that just attacked also forces
/// a rescan and resets abilities.
fn out_of_range(c: &mut impl TickCalls, combat: Ptr, data: Ptr, s: Ptr, was: bool, mods: Ptr) -> R<()> {
    no_attack(c, combat, s)?;
    let reset = if mods != 0 && immunity_check(c, mods, 0x13)? { c.reset_override(mods)? } else { c.u8(data, 0xd0, "data+0xd0")? != 0 };
    if was && reset {
        c.set_i32(combat, 0x20, 0, "+0x20 scan clock")?;
        if mods != 0 {
            c.abilities_reset(mods)?;
        }
        if c.u8(combat, 0x295, "combat+0x295")? != 0 {
            c.set_i32(combat, 0x98, 0, "+0x98")?;
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn slot(c: &mut impl TickCalls, combat: Ptr, data: Ptr, i: u32, st: &mut Slots, was: bool, dtc: i32, alt: bool) -> R<()> {
    let s = combat + 4 * i as u64;
    let self_aoe = c.u8(data, 0xdb, "data+0xdb SelfAsAoeCenter")? != 0 && c.u8(data, 0xdf, "data+0xdf CanAttackWhileMoving")? != 0;
    let mut blocked = c.u8(combat, 0x282, "combat+0x282 summon hold")? != 0;
    let mods = mods_of(c, combat)?;
    if mods != 0 {
        blocked |= immunity_check(c, mods, 0x39)?;
    }
    let t = c.ptr(combat + 8 * i as u64, TARGET, "slot target")?;
    if blocked || (t == 0 && !self_aoe) {
        if c.u8(data, 0xdd, "data+0xdd TargetGroups")? != 0 {
            return group_slot(c, combat, s, i, st, dtc, alt);
        }
        return no_attack(c, combat, s);
    }
    let mut inr = self_aoe || attack_in_range(c, combat, t)? || c.u8(data, 0x24d, "data+0x24d CustomTargetHitBuildingInRange")? != 0;
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    if c.get_type(owner)? == 1 && c.u8(owner, 0x194, "char+0x194 held")? != 0 && c.u8(owner, 0x195, "char+0x195")? == 0 {
        inr = false;
    }
    if !was && inr {
        st.new_target = true;
        let d = c.i32(data, 0x1e8, "data+0x1e8 NewTargetAttackDelay")?;
        c.set_i32(s, WIND, d, "wind (new target)")?;
    } else if c.i32(s, WIND, "slot wind")? < 1 && !inr {
        return out_of_range(c, combat, data, s, was, mods);
    }
    if !wind(c, combat, s, st, dtc, alt)? {
        return Ok(());
    }
    let (count, step) = burst(c, combat, alt)?;
    if step < 1 || count < 1 {
        match st.volley {
            Some(per) => {
                let k = per.get(i as usize).copied().unwrap_or(0);
                for _ in 0..k {
                    c.fire(combat, i, st.new_target, alt)?;
                }
                st.volley_fired |= k >= 1;
            }
            None => c.fire(combat, i, st.new_target, alt)?,
        }
    } else {
        let (old, new) = burst_shot(c, combat, s, step, dtc, alt)?;
        let (old, new) = (old % (count + 1), new % (count + 1));
        if new <= old {
            return Ok(());
        }
        c.fire(combat, i, st.new_target, alt)?;
        if new != count {
            return Ok(());
        }
    }
    let cd = cooldown(c, combat)?;
    c.set_i32(s, BURST, 0, "burst")?;
    c.set_i32(s, COOL, cd, "cooldown")?;
    if inr { carry(c, combat, s, alt) } else { c.set_i32(s, WIND, 0, "wind") }
}

pub fn attack_block(c: &mut impl TickCalls, combat: Ptr, dt: i32, dtc: i32, alt: bool) -> R<()> {
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let n = c.i32(combat, 0x24, "combat+0x24 slots")?;
    let targets = (0..n.max(0) as u64).map(|i| c.ptr(combat + 8 * i, TARGET, "slot target")).collect::<R<Vec<_>>>()?;
    let up = if c.u8(data, 0xdd, "data+0xdd TargetGroups")? != 0 {
        c.i32(combat, 0x38c, "combat+0x38c group count")? < 1 && c.i32(combat, BURST, "combat+0x168 burst")? < 1
    } else {
        targets.iter().all(|&t| t == 0)
    };
    let p = c.i32(combat, PREPARE, "combat+0x190 prepare")?;
    let p = if up { p.wrapping_add(dt).min(c.i32(data, 0x14, "data+0x14 PrepareSpeed")?) } else { p.wrapping_sub(dt).max(0) };
    c.set_i32(combat, PREPARE, p, "+0x190 prepare")?;
    let was = c.u8(combat, ATTACKED, "combat+0x280 attacked")? != 0;
    set_u8(c, combat, ATTACKED, 0, "+0x280 attacked")?;
    if ammo_count(c, combat, data)? > 0 {
        let v = c.i32(combat, 0x268, "combat+0x268 ammo countdown")?.wrapping_sub(1);
        if v >= 0 {
            c.set_i32(combat, 0x268, v, "+0x268 ammo countdown")?;
        }
    }
    let mut st = Slots { all_fired: true, ..Default::default() };
    if let Some(shots) = volley_shots(c, combat, data, alt)? {
        st.volley = Some(volley(c, combat, data, shots)?);
    }
    let mut i = 0;
    while i < c.i32(combat, 0x24, "combat+0x24 slots")? {
        let kc = c.i32(combat + 4 * i as u64, KILL_COOL, "slot kill cooldown")?;
        if kc >= 1 {
            c.set_i32(combat + 4 * i as u64, KILL_COOL, kc.wrapping_sub(dt).max(0), "kill cooldown")?;
        }
        slot(c, combat, data, i as u32, &mut st, was, dtc, alt)?;
        let s = combat + 4 * i as u64;
        if c.i32(s, PENDING_D2, "slot Damage2 wait")? == 0 && c.i32(s, 0x418, "slot +0x418 Damage2 point")? >= 0 {
            c.damage2_land(combat, i as u32)?;
        }
        i += 1;
    }
    if i >= 1 && st.volley_fired {
        for i in 0..c.i32(combat, 0x24, "combat+0x24 slots")?.max(0) as u64 {
            let cd = cooldown(c, combat)?;
            c.set_i32(combat + 4 * i, COOL, cd, "cooldown (volley)")?;
            c.set_i32(combat + 4 * i, BURST, 0, "burst")?;
            c.set_i32(combat + 4 * i, WIND, 0, "wind")?;
        }
    }
    if i >= 1 && !st.all_fired {
        return Ok(());
    }
    if c.u8(combat, 0x27f, "combat+0x27f provoked")? != 0 {
        c.write(combat + TARGET, 8, 0, "target (provoke clear)")?;
        c.write(combat + GOAL, 8, 0, "goal")?;
        c.set_i32(combat, LOCK, 0, "pick lock")?;
        set_u8(c, combat, 0x27f, 0, "+0x27f provoked")?;
    }
    Ok(())
}
