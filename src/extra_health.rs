//! Spells that grant extra health to friendly characters in their radius, within the spell's housing limit.
use super::ability::immunity_check;
use super::area_hit::AreaCalls;
use super::boost_aura::{housing, housing_order};
use super::grid::characters;
use super::hit::{HP, HitCalls};
use super::hp_override::override_hp;
use super::mem::{Ptr, R};
use super::object::{hitpoint_getter, modifier_lookup};
use super::projectile_land::ProjCalls;
use super::spell_tick::{lv, radius, scalar};
use super::target_class::target_class;

/// `min` and `max` are already scaled by 100.
pub(crate) struct Boost {
    pub permil: i32,
    pub min: i32,
    pub max: i32,
    pub ms: i32,
}

pub fn extra_health(c: &mut impl ProjCalls, s: Ptr, ox: i32, oy: i32) -> R<()> {
    let permil = lv(c, s, 0x2b8, "SpellData+0x2b8 ExtraHealthPermil")?;
    let boost_ms = lv(c, s, 0x140, "SpellData+0x140 BoostTimeMS")?;
    let ms = if boost_ms != 0 { boost_ms } else { scalar(c, s, 0x26c, "SpellData+0x26c HitTimeMS")?.wrapping_add(0x40) };
    let b = Boost {
        permil,
        min: lv(c, s, 0x2c0, "SpellData+0x2c0 ExtraHealthMin")?.wrapping_mul(100),
        max: lv(c, s, 0x2c8, "SpellData+0x2c8 ExtraHealthMax")?.wrapping_mul(100),
        ms,
    };
    let at = (c.i32(s, 0x20, "spell+0x20 x")?.wrapping_add(ox), c.i32(s, 0x24, "spell+0x24 y")?.wrapping_add(oy));
    let r = radius(c, s)?;
    let team = c.i32(s, 0x150, "spell+0x150 team")?;
    let layer = c.i32(s, 0x1ac, "spell+0x1ac layer")?;
    let limit = lv(c, s, 0x198, "SpellData+0x198 HousingLimit")?;
    let mut list = gather(c, at, r, layer)?;
    if limit >= 1 {
        housing_order(c, &mut list)?;
    }
    let skip = c.ptr(s, 0x1d0, "spell+0x1d0")?;
    let mask = scalar(c, s, 0x40c, "SpellData+0x40c immunity mask")? as u32;
    let mut taken = 0i32;
    for obj in list {
        let hp = hitpoint_getter(c, obj)?;
        if c.hp_i32(hp, HP, "hp+0x20 hp")? == 0 || c.i32(hp, 0x14, "hp+0x14 team")? != team || obj == skip
            || target_class(c, obj)? & mask != 0 {
            continue;
        }
        if limit >= 1 {
            if taken >= limit {
                break;
            }
            let h = housing(c, obj)?;
            if h.wrapping_add(taken) > limit {
                continue;
            }
            taken = taken.wrapping_add(h);
        }
        max_hp_boost(c, hp, &b)?;
    }
    Ok(())
}

/// Burrowed characters are skipped. Layer 0 selects flyers, 1 walkers and anything else both.
fn gather(c: &mut impl ProjCalls, at: (i32, i32), radius: i32, layer: i32) -> R<Vec<Ptr>> {
    let mask = match layer {
        0 => 1,
        1 => 2,
        _ => 0,
    };
    chars_within(c, at, radius, mask)
}

/// `mask` is 1 for flyers, 2 for walkers and 0 for all.
pub(crate) fn chars_within(c: &mut impl AreaCalls, at: (i32, i32), radius: i32, mask: i32) -> R<Vec<Ptr>> {
    let mut out = Vec::new();
    for obj in characters(c, at, radius)? {
        if mask == 0 || (mask == 1) == (c.u8(obj, 0x190, "char+0x190 flying")? != 0) {
            out.push(obj);
        }
    }
    Ok(out)
}

/// A larger boost replaces the current one and keeps the HP ratio. An equal one only extends the timer.
pub(crate) fn max_hp_boost(c: &mut impl HitCalls, hp: Ptr, b: &Boost) -> R<()> {
    boost_set(c, hp, b, false)
}

/// A `forced` boost replaces any current one. A health override ability changes the base max HP.
pub(crate) fn boost_set(c: &mut impl HitCalls, hp: Ptr, b: &Boost, forced: bool) -> R<()> {
    let cur = c.hp_i32(hp, HP, "hp+0x20 hp")?;
    if cur <= 0 {
        return Ok(());
    }
    let mut base = c.i32(hp, 0x18, "hp+0x18 base max hp")?;
    let owner = c.ptr(hp, 8, "hp+0x8 owner")?;
    let mods = modifier_lookup(c, owner)?;
    if mods != 0 && immunity_check(c, mods, 0x3e)? {
        base = override_hp(c, mods)?;
    }
    let raw = (base as i64 * b.permil as i64 / 1000) as i32;
    let boost = if raw <= b.min { b.min } else if b.max != 0 && b.max <= raw { b.max } else { raw };
    let have = c.i32(hp, 0x3c, "hp+0x3c max-hp boost")?;
    if !forced && boost < have {
        return Ok(());
    }
    if !forced && boost == have {
        let t = c.i32(hp, 0x34, "hp+0x34 max-hp change timer")?;
        return c.set_i32(hp, 0x34, b.ms.max(t), "hp+0x34 max-hp change timer");
    }
    c.set_i32(hp, 0x3c, boost, "hp+0x3c max-hp boost")?;
    c.set_i32(hp, 0x40, b.max, "hp+0x40 max-hp boost max")?;
    c.set_i32(hp, 0x34, b.ms, "hp+0x34 max-hp change timer")?;
    c.set_i32(hp, 0x38, b.permil, "hp+0x38 max-hp boost permil")?;
    c.set_i32(hp, 0x44, b.min, "hp+0x44 max-hp boost min")?;
    let max = c.i32(hp, 0x1c, "hp+0x1c max hp")? as i64;
    let permille = if max != 0 { cur as i64 * 1000 / max } else { 0 };
    let new = (permille * (boost as i64 + base as i64) / 1000) as i32;
    c.set_i32(hp, 0x1c, boost.wrapping_add(base), "hp+0x1c max hp")?;
    c.set_hp_i32(hp, HP, new.max(1), "hp+0x20 hp (max-HP boost)")
}
