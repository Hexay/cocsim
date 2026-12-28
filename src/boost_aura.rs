//! A spell's speed, damage and attack speed boosts on the characters in its radius.
use std::cmp::Ordering;

use super::air_sweeper::boost_slot;
use super::grid::characters as gather;
use super::leap::DATA_HOUSING;
use super::mem::{Mem, Ptr, R, missing};
use super::object::{combat_getter, hitpoint_getter, movement_getter};
use super::projectile_land::ProjCalls;
use super::spell_status::prop_5f;
use super::spell_tick::{lv, radius, scalar};
use super::target_class::target_class;
use super::step::is_siege;
use super::target_tests::is_hero;

#[derive(Clone, Debug)]
pub struct Boost {
    pub speed: i32,
    pub speed2: i32,
    pub damage: i32,
    pub attack_speed: i32,
    /// 16 ms sub-steps
    pub ticks: i32,
    /// p8 BoostLinkedToPoison: the duration stretches to the victim's remaining poison
    pub linked: bool,
    /// Movement boost slot.
    pub mov_slot: u32,
    /// Combat boost slot. -1 is the slot for negative boosts.
    pub slot: i32,
}

/// The area uses the same strike offset as the damage pulse.
pub fn boost_aura(c: &mut impl ProjCalls, s: Ptr) -> R<()> {
    let (ox, oy) = if scalar(c, s, 0x27c, "SpellData+0x27c RandomRadiusAffectsOnlyGfx")? != 0 {
        (0, 0)
    } else {
        (c.i32(s, 0x154, "spell+0x154 strike x")?, c.i32(s, 0x158, "spell+0x158 strike y")?)
    };
    let team = c.i32(s, 0x150, "spell+0x150 team")?;
    let side = if scalar(c, s, 0x408, "SpellData+0x408 BoostDefenders")? != 0 { (team != 1) as i32 } else { team };
    let linked = scalar(c, s, 0x27d, "SpellData+0x27d BoostLinkedToPoison")? != 0;
    let damage = lv(c, s, 0x158, "SpellData+0x158 DamageBoostPercent")?;
    let b = Boost {
        speed: lv(c, s, 0x148, "SpellData+0x148 SpeedBoost")?,
        speed2: lv(c, s, 0x150, "SpellData+0x150 SpeedBoost2")?,
        damage,
        attack_speed: lv(c, s, 0x2d8, "SpellData+0x2d8 AttackSpeedBoost")?,
        ticks: lv(c, s, 0x140, "SpellData+0x140 BoostTimeMS")? / 16,
        linked,
        mov_slot: if linked { 3 } else { (damage == 0) as u32 },
        slot: if linked { -1 } else { 0 },
    };
    let x = c.i32(s, 0x20, "spell+0x20 x")?.wrapping_add(ox);
    let y = c.i32(s, 0x24, "spell+0x24 y")?.wrapping_add(oy);
    let r = radius(c, s)?;
    let skip = c.ptr(s, 0x1d0, "spell+0x1d0")?;
    let mask = scalar(c, s, 0x40c, "SpellData+0x40c immunity mask")? as u32;
    let limit = lv(c, s, 0x198, "SpellData+0x198 HousingLimit")?;
    area_boost(c, s, (x, y), r, &b, side, skip, mask, limit)
}

/// Affects living characters of team `side` in the radius that can fight, except `skip` and masked classes.
#[allow(clippy::too_many_arguments)]
pub fn area_boost(c: &mut impl ProjCalls, src: Ptr, at: (i32, i32), r: i32, b: &Boost, side: i32, skip: Ptr, mask: u32,
              limit: i32) -> R<()> {
    let mut list = gather(c, at, r)?;
    if limit >= 1 {
        housing_order(c, &mut list)?;
    }
    let mut taken = 0i32;
    // A spell of the boosted team also spares units with certain abilities.
    let own = src != 0 && c.get_type(src)? == 7 && c.i32(src, 0x150, "spell+0x150 team")? == side;
    let damage_only = b.damage > 0 && (b.speed | b.speed2 | b.attack_speed) == 0;
    for obj in list {
        let hp = hitpoint_getter(c, obj)?;
        if hp == 0 || c.i32(hp, 0x20, "hp+0x20 hp")? == 0 || obj == skip || c.i32(hp, 0x14, "hp+0x14 team")? != side
            || target_class(c, obj)? & mask != 0 || (own && prop_5f(c, obj)?) || combat_getter(c, obj)? == 0
        {
            continue;
        }
        if damage_only {
            let data = c.ptr(obj, 0x18, "obj+0x18 data")?;
            if c.def_word(data, 0x436, "CharacterData+0x436")? != 0 {
                continue;
            }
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
        level_boost(c, obj, b)?;
    }
    Ok(())
}

/// Siege machines count a multiple of their housing space.
pub(super) fn housing(c: &mut impl ProjCalls, obj: Ptr) -> R<i32> {
    let data = c.ptr(obj, 0x18, "obj+0x18 data")?;
    let level = c.i32(obj, 0x140, "obj+0x140 level")?;
    let h = c.level_word(data, DATA_HOUSING, level, "CharacterData HousingSpace")? as i32;
    Ok(if is_siege(c, obj)? { c.global_i32(0x3a8)?.wrapping_mul(h) } else { h })
}

/// Units that are not held come first, then heroes, then larger housing, then lower global id.
pub(super) fn housing_order(c: &mut impl ProjCalls, list: &mut Vec<Ptr>) -> R<()> {
    let mut keyed = Vec::with_capacity(list.len());
    for &obj in list.iter() {
        let free = c.i32(obj, 0x144, "char+0x144")? < 1 && c.i32(obj, 0x148, "char+0x148 spawn wait")? < 1;
        let hero = is_hero(c, obj)?;
        let h = if hero { 0 } else { housing(c, obj)? };
        keyed.push((obj, free, hero, h, c.i32(obj, 0x30, "obj+0x30 gid")?));
    }
    let less = |a: &(Ptr, bool, bool, i32, i32), b: &(Ptr, bool, bool, i32, i32)| {
        if a.1 != b.1 {
            return a.1;
        }
        if !(a.2 && b.2) {
            if a.2 || b.2 {
                return a.2;
            }
            let d = b.3.wrapping_sub(a.3);
            if d != 0 {
                return d < 0;
            }
        }
        a.4.wrapping_sub(b.4) < 0
    };
    keyed.sort_by(|a, b| if less(a, b) { Ordering::Less } else if less(b, a) { Ordering::Greater } else { Ordering::Equal });
    *list = keyed.into_iter().map(|k| k.0).collect();
    Ok(())
}

/// Heroes take `SpeedBoost2`, scaled by a global, unless `SpeedBoost` is below 1. Other characters take it only with a
/// preferred target.
pub fn level_boost(c: &mut impl ProjCalls, obj: Ptr, b: &Boost) -> R<()> {
    let mov = movement_getter(c, obj)?;
    let hp = hitpoint_getter(c, obj)?;
    let combat = combat_getter(c, obj)?;
    if hp == 0 || combat == 0 {
        return Ok(());
    }
    let mut ticks = b.ticks;
    if b.linked {
        ticks = ticks.max(poison_ms(c, hp)?.wrapping_mul(60) / 1000);
        if ticks == 0 {
            return Ok(());
        }
    }
    let master = c.ptr(combat, 0x498, "combat+0x498 master")?;
    let who = if master != 0 { master } else { obj };
    let mut speed = b.speed2;
    if is_hero(c, who)? {
        if b.speed < 1 {
            speed = c.global_i32(0x100)?.wrapping_mul(b.speed) / 100;
        }
    } else if c.get_type(who)? != 1 || level_preferred_target(c, who)? == 0 {
        speed = b.speed;
    }
    let mut damage = b.damage;
    if is_hero(c, obj)? {
        damage = c.global_i32(0xfc)?.wrapping_mul(damage) / 100;
    }
    let mut attack_speed = b.attack_speed;
    if b.linked && c.get_type(obj)? == 1 {
        let data = c.ptr(obj, 0x18, "obj+0x18 data")?;
        if c.def_word(data, 0x234, "CharacterData+0x234")? != 0 {
            attack_speed = c.global_i32(0x778)?.wrapping_mul(attack_speed) / 100;
            speed = c.global_i32(0x780)?.wrapping_mul(speed) / 100;
        }
    }
    apply_boost(c, combat, damage, attack_speed, ticks / 4, b.slot)?;
    if mov != 0 {
        boost_slot(c, mov, speed, ticks, b.mov_slot)?;
    }
    Ok(())
}

/// The preferred target of the character's level data.
fn level_preferred_target(c: &mut impl Mem, who: Ptr) -> R<Ptr> {
    let combat = combat_getter(c, who)?;
    if combat == 0 {
        return missing("no CharacterData+0x108 level entry of a character without combat");
    }
    c.ptr(combat, 0x230, "combat+0x230 PreferredTarget")
}

/// Remaining poison time in milliseconds.
fn poison_ms(c: &mut impl Mem, hp: Ptr) -> R<i32> {
    let s = c.i32(hp, 0x5c, "hp+0x5c poison")?.wrapping_shl(6) / 10;
    Ok(s.wrapping_add(c.i32(hp, 0x60, "hp+0x60 poison timer")?))
}

/// Each slot keeps the stronger boost, and equal strength keeps the longer timer. Slot -1 holds negative boosts,
/// floored at -100.
pub fn apply_boost(m: &mut impl Mem, combat: Ptr, damage: i32, attack_speed: i32, ticks: i32, slot: i32) -> R<()> {
    if slot == -1 {
        if damage < 0 {
            keep(m, combat, 0x260, 0x25c, damage.max(-100), ticks, true)?;
        }
        if attack_speed < 0 {
            keep(m, combat, 0x3e8, 0x3ec, attack_speed.max(-100), ticks, true)?;
        }
        return Ok(());
    }
    if damage >= 1 {
        let o = (slot as i64 * 4) as u64;
        keep(m, combat, 0x250u64.wrapping_add(o), 0x244u64.wrapping_add(o), damage, ticks, false)?;
    }
    if attack_speed >= 1 {
        keep(m, combat, 0x3e0, 0x3e4, attack_speed, ticks, false)?;
    }
    Ok(())
}

fn keep(m: &mut impl Mem, combat: Ptr, v_off: u64, t_off: u64, v: i32, ticks: i32, lower: bool) -> R<()> {
    let cur = m.i32(combat, v_off, "combat boost value")?;
    if if lower { v < cur } else { cur < v } {
        m.set_i32(combat, v_off, v, "combat boost value")?;
        return m.set_i32(combat, t_off, ticks, "combat boost timer");
    }
    if cur == v && m.i32(combat, t_off, "combat boost timer")? < ticks {
        m.set_i32(combat, t_off, ticks, "combat boost timer")?;
    }
    Ok(())
}
