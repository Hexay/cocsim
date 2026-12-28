//! Lets active spells affect a troop that appears after they were cast, such as a hero brought back by the Phoenix
//! under an Invisibility Spell. Times are 60 Hz sub-steps.
use super::mem::{Ptr, R, missing};
use super::projectile_land::ProjCalls;
use super::spell_tick::{lv, scalar};
use super::target_class::target_class;

pub fn notify_watchers(c: &mut impl ProjCalls, ch: Ptr) -> R<()> {
    if c.global_u8(0x62c)? == 0 {
        return Ok(());
    }
    for s in c.spells()? {
        cloak_refresh(c, s, ch)?;
    }
    Ok(())
}

/// The spell's time left in logic ticks, ⌈sub-steps / 4⌉: HitTimeMS + (pulses + 1) · TimeBetweenHitsMS, each
/// scaled ·60/1000 on its own, less the clock +0x138; 0 when none is left.
pub fn cloak_ticks(hit_ms: i32, every_ms: i32, clock: i32, pulses: i32) -> i32 {
    let every = every_ms.wrapping_mul(60) / 1000;
    let left = (hit_ms.wrapping_mul(60) / 1000).wrapping_sub(clock).wrapping_add(every)
        .wrapping_add(every.wrapping_mul(pulses));
    if left < 1 { 0 } else { ((left as u32).wrapping_add(3) >> 2) as i32 }
}

/// A deployed, unended Invisibility Spell cloaks `ch` for the spell's remaining time if it is in range and that extends
/// its current cloak.
fn cloak_refresh(c: &mut impl ProjCalls, s: Ptr, ch: Ptr) -> R<()> {
    if c.u8(s, 0x15e, "spell+0x15e ended")? != 0 || c.u8(s, 0x15d, "spell+0x15d deployed")? == 0 {
        return Ok(());
    }
    if scalar(c, s, 0x48c, "SpellData+0x48c MasterAura")? != 0 {
        return missing("unsupported MasterAura of a deployed troop");
    }
    if target_class(c, ch)? & scalar(c, s, 0x40c, "SpellData+0x40c immunity mask")? as u32 != 0 {
        return Ok(());
    }
    if lv(c, s, 0x1c8, "SpellData+0x1c8 InvisibilityTime")? == 0 {
        return Ok(());
    }
    let every = lv(c, s, 0x188, "SpellData+0x188 TimeBetweenHitsMS")?;
    let hit = scalar(c, s, 0x26c, "SpellData+0x26c HitTimeMS")?;
    let ticks = cloak_ticks(hit, every, c.i32(s, 0x138, "spell+0x138 clock")?, c.i32(s, 0x148, "spell+0x148 pulses")?);
    if ticks < 1 || c.i32(ch, 0x110, "char+0x110 invisible")? >= ticks {
        return Ok(());
    }
    let (ox, oy) = if scalar(c, s, 0x27c, "SpellData+0x27c RandomRadiusAffectsOnlyGfx")? == 0 {
        (c.i32(s, 0x154, "spell+0x154 strike x")?, c.i32(s, 0x158, "spell+0x158 strike y")?)
    } else {
        (0, 0)
    };
    let dx = c.i32(ch, 0x20, "char+0x20 x")?.wrapping_sub(c.i32(s, 0x20, "spell+0x20 x")?.wrapping_add(ox));
    let dy = c.i32(ch, 0x24, "char+0x24 y")?.wrapping_sub(c.i32(s, 0x24, "spell+0x24 y")?.wrapping_add(oy));
    let mut r = c.i32(s, 0x134, "spell+0x134 radius")?;
    if r < 1 {
        r = lv(c, s, 0x170, "SpellData+0x170 Radius")?;
    }
    if (dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) as u32) < r.wrapping_mul(r) as u32 {
        c.set_i32(ch, 0x110, ticks, "char+0x110 invisible")?;
        c.write(ch + 0x125, 1, 0, "char+0x125")?;
    }
    Ok(())
}
