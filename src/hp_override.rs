//! The health override ability: the max HP it sets and the refresh on activation.
use super::ability::ability_active_with_property;
use super::extra_health::{Boost, boost_set};
use super::hit::{HP, HitCalls};
use super::mem::{Mem, Ptr, R};

/// The largest override among the active abilities of the highest priority.
pub fn override_hp(c: &mut impl Mem, mods: Ptr) -> R<i32> {
    let (mut best, mut prio) = (0, i32::MIN);
    for ab in c.ptr_list(mods, 0x18, 0x24, "abilities+0x18 list")? {
        if !ability_active_with_property(c, ab, 0x3e)? {
            continue;
        }
        let d = c.ptr(ab, 0x10, "ability+0x10 data")?;
        let p = c.i32(d, 0x74, "ability data+0x74 Priority")?;
        if prio != i32::MIN && p < prio {
            return Ok(best);
        }
        prio = if prio == i32::MIN { p } else { prio };
        let row = c.ptr(ab, 0x18, "ability+0x18 level row")?;
        best = best.max(c.i32(row, 0xd4, "ability row+0xd4 HealthOverride")?);
    }
    Ok(best)
}

pub fn health_override(c: &mut impl HitCalls, hp: Ptr) -> R<()> {
    if c.hp_i32(hp, HP, "hp+0x20 hp")? < 1 {
        return Ok(());
    }
    let cap = c.i32(hp, 0x3c, "hp+0x3c max-hp boost")?;
    let b = Boost { permil: c.i32(hp, 0x38, "hp+0x38 max-hp boost permil")?, min: cap, max: cap,
                    ms: c.i32(hp, 0x34, "hp+0x34 max-hp change timer")? };
    boost_set(c, hp, &b, true)
}
