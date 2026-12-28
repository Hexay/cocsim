//! Wind-up, burst, ammo and volley values, each possibly overridden by an ability, and how a volley is dealt to
//! targets.
use super::ability::immunity_check;
use super::attack_range::attack_in_range;
use super::mem::{Mem, Ptr, R};
use super::object::modifier_lookup;
use super::step::TARGET;
use super::tick_calls::TickCalls;
use super::valid::valid;

pub(super) fn mods_of(c: &mut impl Mem, combat: Ptr) -> R<Ptr> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    modifier_lookup(c, owner)
}

fn overridden<C: TickCalls>(c: &mut C, combat: Ptr, prop: i32, get: impl FnOnce(&mut C, Ptr) -> R<i32>,
                            read: impl FnOnce(&mut C) -> R<i32>) -> R<i32> {
    let mods = mods_of(c, combat)?;
    if mods != 0 && immunity_check(c, mods, prop)? { get(c, mods) } else { read(c) }
}

pub fn wind_up(c: &mut impl TickCalls, combat: Ptr, alt: bool) -> R<i32> {
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    overridden(c, combat, 3, |c, m| c.wind_up_override(m), |c| c.i32(data, if alt { 0x1c } else { 0x18 }, "data wind-up"))
}

/// Returns burst count and burst delay.
pub fn burst(c: &mut impl TickCalls, combat: Ptr, alt: bool) -> R<(i32, i32)> {
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let n = overridden(c, combat, 0x42, |c, m| c.burst_override(m, 0x42), |c| c.i32(data, 0x1cc, "data+0x1cc BurstCount"))?;
    let s = overridden(c, combat, 0x43, |c, m| c.burst_override(m, 0x43), |c| c.i32(data, 0x1d0, "data+0x1d0 BurstDelay"))?;
    if alt {
        return Ok((c.i32(data, 0x1d4, "data+0x1d4 AltBurstCount")?, c.i32(data, 0x1d8, "data+0x1d8 AltBurstDelay")?));
    }
    Ok((n, s))
}

pub fn ammo_count(c: &mut impl TickCalls, combat: Ptr, data: Ptr) -> R<i32> {
    overridden(c, combat, 0x79, |c, m| c.ammo_override(m), |c| c.i32(data, 0xf4, "data+0xf4 AmmoCount"))
}

/// The volley's shot count comes from the normal attack mode, even in the alternate one.
pub fn volley_shots(c: &mut impl TickCalls, combat: Ptr, data: Ptr, alt: bool) -> R<Option<i32>> {
    let multi = overridden(c, combat, 0x65, |c, m| c.multi_override(m, 0x65),
                           |c| Ok(c.u8(data, if alt { 0xd9 } else { 0xd3 }, "data MultiTargets")? as i32))?;
    if multi == 0 {
        return Ok(None);
    }
    let hits = overridden(c, combat, 0x67, |c, m| c.multi_override(m, 0x67),
                          |c| Ok(c.u8(data, 0xd4, "data+0xd4 MultiHitsTarget")? as i32))?;
    if hits == 0 {
        return Ok(None);
    }
    let n = overridden(c, combat, 0x66, |c, m| c.multi_override(m, 0x66), |c| {
        Ok(if c.u8(data, 0xd3, "data+0xd3 MultiTargets")? != 0 { c.i32(data, 0xec, "data+0xec NumMultiTargets")? } else { 1 })
    })?;
    Ok(Some(n))
}

/// Deals shots round-robin to the slots whose target is valid and in range.
pub fn volley(c: &mut impl TickCalls, combat: Ptr, data: Ptr, mut shots: i32) -> R<[i32; 8]> {
    let mut per = [0; 8];
    while shots >= 1 {
        let n = c.i32(combat, 0x24, "combat+0x24 slots")?.clamp(0, 8) as usize;
        let mut dealt = false;
        for i in 0..n {
            let t = c.ptr(combat + 8 * i as u64, TARGET, "slot target")?;
            let near = t != 0 && attack_in_range(c, combat, t)?;
            let custom = !near && c.u8(data, 0x24d, "data+0x24d CustomTargetHitBuildingInRange")? != 0;
            if valid(c, combat, t)? && (near || custom) && shots >= 1 {
                per[i] += 1;
                shots -= 1;
                dealt = true;
            }
        }
        if n == 0 || !dealt {
            break;
        }
    }
    Ok(per)
}
