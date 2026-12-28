//! The absorbing barrier (Royal Champion's Shield Brooch): its radius, stopping shots, gaining charge and releasing it
//! as a burst.
use super::ability_arrow::ArrowCalls;
use super::ability_spell::character_cast;
use super::fire_aim::set_length;
use super::hit::HitCalls;
use super::hit_spell::Word;
use super::mem::{Mem, Ptr, R};
use super::object::{hitpoint_getter, modifier_lookup};
use super::projectile_land::{PIERCE, SPLASH, TARGET, WAVE};
use super::vt::{x, y};

const CHARGE: u64 = 4;

pub fn barrier_radius(c: &mut impl Mem, t: Ptr) -> R<i32> {
    let mods = modifier_lookup(c, t)?;
    if mods == 0 {
        return Ok(0);
    }
    let mut r = 0;
    for a in c.ptr_list(mods, 0x18, 0x24, "abilities+0x18 list")? {
        if c.u8(a, 0xca, "ability+0xca active")? != 0 {
            let d = c.ptr(a, 0x18, "ability+0x18 data")?;
            r = r.max(c.i32(d, 0x260, "ability data+0x260 barrier radius")?);
        }
    }
    Ok(r)
}

/// A tracking shot from the other team that is inside the barrier or reaches it this step is stopped at its rim.
pub fn arrival_test(c: &mut impl HitCalls, p: Ptr, step: i32) -> R<bool> {
    let t = c.ptr(p, TARGET, "proj+0x168 target")?;
    if t == 0 || c.i32(p, 0x198, "proj+0x198 damage")? < 1 || c.i32(p, SPLASH, "proj+0x1c4 splash")? >= 1
        || c.u8(p, PIERCE, "proj+0x281 pierce")? != 0 || c.i32(p, WAVE, "proj+0x20c wave")? >= 1 {
        return Ok(false);
    }
    let r = barrier_radius(c, t)?;
    let hp = hitpoint_getter(c, t)?;
    if r <= 0 || hp == 0 {
        return Ok(false);
    }
    if c.i32(hp, 0x14, "hp+0x14 team")? == c.i32(p, 0x1c8, "proj+0x1c8 team")? || c.hp_i32(hp, 0x20, "hp+0x20 hp")? <= 0 {
        return Ok(false);
    }
    let near = r.wrapping_add(step >> 3);
    let (tx, ty) = (x(c, t)?, y(c, t)?);
    let (dx, dy) = (c.i32(p, 0x20, "proj+0x20 x")?.wrapping_sub(tx), c.i32(p, 0x24, "proj+0x24 y")?.wrapping_sub(ty));
    if dx.wrapping_abs() > near || dy.wrapping_abs() > near {
        return Ok(false);
    }
    let d2 = dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) as u32;
    if d2 > near.wrapping_mul(near) as u32 {
        return Ok(false);
    }
    if d2 > r.wrapping_mul(r) as u32 {
        let v = set_length((dx, dy), r);
        c.set_i32(p, 0x178, v.0, "proj+0x178 vector (barrier)")?;
        c.set_i32(p, 0x17c, v.1, "proj+0x17c vector (barrier)")?;
        let at = (v.0.wrapping_add(tx).wrapping_mul(8), v.1.wrapping_add(ty).wrapping_mul(8));
        c.set_i32(p, 0x24c, at.0, "proj+0x24c position (barrier)")?;
        c.set_i32(p, 0x250, at.1, "proj+0x250 position (barrier)")?;
        c.set_i32(p, 0x20, at.0 >> 3, "obj+0x20 position")?;
        c.set_i32(p, 0x24, at.1 >> 3, "obj+0x24 position")?;
    }
    Ok(true)
}

pub fn absorb(c: &mut impl Mem, mods: Ptr, dmg: i32) -> R<()> {
    if dmg < 1 {
        return Ok(());
    }
    for ab in c.ptr_list(mods, 0x18, 0x24, "abilities+0x18 list")? {
        if c.u8(ab, 0xca, "ability+0xca active")? == 0 {
            continue;
        }
        let d = c.ptr(ab, 0x18, "ability+0x18 data")?;
        let max = c.i32(d, 0x268, "ability data+0x268 AbsorbChargeMax")?;
        if max > 0 {
            let v = c.i32(ab, CHARGE, "ability+0x4 charge")?.wrapping_add(dmg).min(max);
            c.set_i32(ab, CHARGE, v, "no ability+0x4 charge word")?;
        }
    }
    Ok(())
}

/// The burst's damage and radius scale with the charge percent, which is at most 100.
pub fn burst(c: &mut impl ArrowCalls, ab: Ptr, pct: i32) -> R<()> {
    let d = c.ptr(ab, 0x18, "ability+0x18 data")?;
    let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
    let at = (c.i32(owner, 0x20, "char+0x20 x")?, c.i32(owner, 0x24, "char+0x24 y")?);
    let cols = [(0x158, "ability data+0x158 CastSpell"), (0x168, "ability data+0x168 CastSpellLevel")];
    let Some(mut cast) = character_cast(c, ab, d, cols, at)? else { return Ok(()) };
    let boost = cast.words.iter().find(|w| w.0 == 0x1bc).map(|w| w.2 as u32 as i32);
    let pct_boost = boost.map_or(pct, |b| b.wrapping_add(100).wrapping_mul(pct) / 100);
    let min = c.i32(d, 0x264, "ability data+0x264 AbsorbBurstRadiusMin")?;
    let full = c.level_word(cast.data, 0x170, cast.lvl, "SpellData+0x170 Radius")? as i32;
    let radius = full.wrapping_sub(min).wrapping_mul(pct) / 100 + min;
    cast.words.retain(|w| w.0 != 0x1bc);
    cast.words.push((0x1bc, 4, pct_boost.wrapping_sub(100) as u32 as u64));
    cast.words.extend(radius_words(c, cast.data, full, radius)?);
    c.cast_hit_spell(cast)
}

/// Also scales the deploy effects when the spell asks for it.
fn radius_words(c: &mut impl Mem, spell: Ptr, full: i32, radius: i32) -> R<Vec<Word>> {
    let mut words: Vec<Word> = vec![(0x134, 4, radius as u32 as u64)];
    if c.level_word(spell, 0x2e2, 0, "SpellData+0x2e2 ScaleDeployEffects")? != 0 {
        let r = if radius < 1 { full } else { radius };
        words.push((0x168, 4, (r.wrapping_mul(100) / 512) as u32 as u64));
    }
    Ok(words)
}
