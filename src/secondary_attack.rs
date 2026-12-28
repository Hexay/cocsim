//! The attack of a building with fixed targeting: it fires along its turret at a steady pace, without a target.
use super::ability::fixed_targeting;
use super::attack_volley::{burst, wind_up};
use super::mem::{Mem, Ptr, R};
use super::object::modifier_lookup;
use super::step::set_u8;
use super::tick_calls::TickCalls;
use super::turret_slew::turn_speed;

const ANGLE: u64 = 0x15c;
const WAIT: u64 = 0x1a0;
const BURST: u64 = 0x1a4;

pub fn secondary(c: &mut impl TickCalls, combat: Ptr, dtc: i32, alt: bool) -> R<()> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let mods = modifier_lookup(c, owner)?;
    if mods == 0 || !fixed_targeting(c, mods)? {
        return Ok(());
    }
    let turns = turn_speed(c, owner)? != 0;
    if !turns && degrees(c, owner)? % 90 != 0 {
        c.set_i32(owner, ANGLE, 0, "bld+0x15c turret angle")?;
    }
    let wait = c.i32(combat, WAIT, "combat+0x1a0 secondary wait")?.wrapping_add(dtc);
    c.set_i32(combat, WAIT, wait, "+0x1a0 secondary wait")?;
    if wait < wind_up(c, combat, alt)? {
        return Ok(());
    }
    let (shots, step) = burst(c, combat, false)?;
    set_u8(c, combat, 0x280, 1, "+0x280 attacked")?;
    if !turns && c.i32(combat, 0x110, "combat+0x110 shots")? != 0 {
        let a = (degrees(c, owner)? + 90) % 360;
        c.set_i32(owner, ANGLE, a * 1000, "bld+0x15c turret angle")?;
    }
    if shots >= 1 {
        let old = c.i32(combat, BURST, "combat+0x1a4 secondary burst")?;
        let now = old.wrapping_add(dtc);
        c.set_i32(combat, BURST, now, "+0x1a4 secondary burst")?;
        let index = |v: i32| (step - 1).wrapping_add(v) / step % (shots + 1);
        if index(now) <= index(old) {
            return Ok(());
        }
        c.fire(combat, 0, false, alt)?;
        if index(now) != shots {
            return Ok(());
        }
        set_u8(c, combat, 0x280, 0, "+0x280 attacked")?;
        c.set_i32(combat, BURST, 0, "+0x1a4 secondary burst")?;
    } else {
        c.fire(combat, 0, false, alt)?;
    }
    c.set_i32(combat, WAIT, 0, "+0x1a0 secondary wait")
}

fn degrees(c: &mut impl Mem, owner: Ptr) -> R<i32> {
    Ok(c.i32(owner, ANGLE, "bld+0x15c turret angle")? / 1000)
}
