//! Shrink spells slow the enemy characters in their radius. The health ratio of their data has no effect.
use super::air_sweeper::boost_slot;
use super::area_hit::targetable;
use super::extra_health::chars_within;
use super::mem::{Ptr, R};
use super::object::{combat_getter, hitpoint_getter, movement_getter};
use super::projectile_land::ProjCalls;
use super::spell_tick::{radius, scalar};
use super::target_class::target_class;

pub fn shrink(c: &mut impl ProjCalls, s: Ptr, at: (i32, i32)) -> R<()> {
    let ratio = scalar(c, s, 0x3d8, "SpellData+0x3d8 ShrinkReduceSpeedRatio")?;
    let ticks = c.global_i32(0x490)?.wrapping_mul(1000) / 64;
    let team = c.i32(s, 0x150, "spell+0x150 team")?;
    let mask = scalar(c, s, 0x40c, "SpellData+0x40c immunity mask")? as u32;
    let r = radius(c, s)?;
    for obj in chars_within(c, at, r, 0)? {
        let combat = combat_getter(c, obj)?;
        if !targetable(c, obj)?
            || (combat != 0 && (c.i32(combat, 0x278, "combat+0x278")? > 0 || c.ptr(combat, 0x4a0, "combat+0x4a0")? != 0)) {
            continue;
        }
        let hp = hitpoint_getter(c, obj)?;
        if (hp != 0 && c.i32(hp, 0x14, "hp+0x14 team")? == team) || target_class(c, obj)? & mask != 0 {
            continue;
        }
        let mov = movement_getter(c, obj)?;
        if mov != 0 {
            boost_slot(c, mov, ratio, ticks << 2, 5)?;
        }
    }
    Ok(())
}
