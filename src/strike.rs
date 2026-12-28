//! A direct melee or instant attack: computes the damage and its modifiers, applies the hit and any reflected damage,
//! or splashes it when `DamageRadius` is set.
use super::ability::{damage_radius, extra_damage_target, hero_percent_override, immunity_check, priority_max};
use super::area_hit::{Area, AreaCalls, area_hit};
use super::chain::{chain_distance, keeps_original};
use super::chain_columns::status_values;
use super::spell_status::hit_status;
use super::reflect::reflects_damage;
use super::range::level_index;
use super::hit::{HitCalls, hit};
use super::hit_poison::ability_on_hit;
use super::leap::blast_push;
use super::projectile_land::ProjCalls;
use super::bucket::prefer_helper;
use super::mem::{Mem, Ptr, R, missing};
use super::object::{combat_getter, hitpoint_getter, modifier_lookup};
use super::target_class::{DEF_CLASS_72, DEF_CLASS_73, DEF_STORAGE_MAIN};
use super::target_tests::is_hero;
use super::vt::{flies, x, y};

/// Attack damage of a character without abilities: the level's base value, hero equipment and then boosts.
fn damage(c: &mut impl HitCalls, combat: Ptr, owner: Ptr) -> R<i32> {
    damage_with(c, combat, owner, false)
}

/// `skip` leaves out the ability's damage bonus.
fn damage_with(c: &mut impl HitCalls, combat: Ptr, owner: Ptr, skip: bool) -> R<i32> {
    let mods = modifier_lookup(c, owner)?;
    let mut base = if !skip && mods != 0 && immunity_check(c, mods, 4)? {
        crate::ability::ability_damage(c, mods)?
    } else {
        damage_part(c, combat, owner)?
    };
    if c.get_type(owner)? == 0 {
        base = base.wrapping_add(super::mini_level::damage(c, combat, owner)?);
    } else {
        let hp = hitpoint_getter(c, owner)?;
        if c.i32(hp, 0x14, "hp+0x14 team")? == 0 && c.i32(owner, 0x20c, "char+0x20c equipment count")? >= 1 {
            base = base.wrapping_add(gear_damage(c, combat, owner)?);
        }
    }
    let level = c.ptr(owner, 8, "obj+0x8 level")?;
    let state = c.ptr(level, 0x58, "level+0x58 state")?;
    if c.ptr(state, 0x88, "level state+0x88")? != 0 {
        return missing("unsupported level damage modifier");
    }
    let b = c.i32(combat, 0x250, "combat+0x250 boost")?.max(c.i32(combat, 0x254, "combat+0x254 boost")?)
        .max(c.i32(combat, 0x258, "combat+0x258 boost")?);
    let p1 = if b >= 1 { b.wrapping_mul(base) / 100 } else { 0 };
    let p2 = if c.i32(combat, 0x25c, "combat+0x25c weaken timer")? >= 1 {
        c.i32(combat, 0x260, "combat+0x260 weaken")?.wrapping_mul(base) / 100
    } else {
        0
    };
    let x = c.i32(combat, 0x470, "combat+0x470")?;
    let p3 = if x != 0 { x.wrapping_mul(base) / 100 } else { 0 };
    let flat = if mods != 0 { extra_damage_flat(c, mods)? } else { 0 };
    Ok(p2 + p1 + p3 + base + flat)
}

/// Sum of the equipment damage contributions.
fn gear_damage(c: &mut impl HitCalls, combat: Ptr, owner: Ptr) -> R<i32> {
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let ms = c.i32(data, 0x20, "data+0x20 cooldown")?.wrapping_add(c.i32(data, 0x18, "data+0x18 hit time")?);
    Ok(c.gear_dps(owner)?.iter().fold(0i32, |s, &d| s.wrapping_add(d.wrapping_mul(ms) / 10)))
}

fn extra_damage_flat(c: &mut impl HitCalls, mods: Ptr) -> R<i32> {
    let mut v = 0i32;
    for ab in c.ptr_list(mods, 0x18, 0x24, "abilities+0x18 list")? {
        if crate::ability::ability_active_with_property(c, ab, 0x2f)? {
            let data = c.ptr(ab, 0x18, "ability+0x18 data")?;
            v = v.wrapping_add(c.i32(data, 0x8c, "ability data+0x8c ExtraDamageFlat")?);
        }
    }
    Ok(v)
}

/// The damage value for this hit: it differs for multi-target, alternate mode and ramping damage.
fn damage_part(c: &mut impl HitCalls, combat: Ptr, owner: Ptr) -> R<i32> {
    let base = c.i32(combat, 0x94, "combat+0x94 damage")?;
    let level = c.ptr(owner, 8, "obj+0x8 level")?;
    let idx = level_index(c, level)?;
    let alt = (c.i32(combat, 0x2ac, "combat+0x2ac alt-range bits")? as u32) >> (idx & 31) & 1 != 0;
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let mods = modifier_lookup(c, owner)?;
    let multi = if mods != 0 && immunity_check(c, mods, 0x65)? {
        crate::ability::multi_targets(c, mods)?
    } else {
        c.u8(data, if alt { 0xd9 } else { 0xd3 }, "data+0xd3 MultiTargets")? != 0
    };
    if multi {
        return c.i32(data, 0x24, "data+0x24 damage row 0");
    }
    if alt {
        return c.i32(data, 0x28, "data+0x28 alt damage row");
    }
    if mods != 0 && immunity_check(c, mods, 0x13)? {
        return missing("unsupported IncreasingDamage override (ability=0x13)");
    }
    if c.u8(data, 0xd0, "data+0xd0 IncreasingDamage")? == 0 {
        return Ok(base);
    }
    match ramp_stage(c, combat, owner, data)? {
        2 => c.i32(data, 0x10c, "data+0x10c damage row 2"),
        1 => c.i32(data, 0x108, "data+0x108 damage row 1"),
        _ => Ok(base),
    }
}

/// The ramp stage from the ramp time against `Lv2SwitchTime` and `Lv3SwitchTime`.
pub(super) fn ramp_stage(c: &mut impl HitCalls, combat: Ptr, owner: Ptr, data: Ptr) -> R<i32> {
    let v = if c.u8(combat, 0x295, "combat+0x295 ramp on +0x20")? != 0 {
        c.i32(combat, 0x20, "combat+0x20 ramp")?
    } else if c.get_type(owner)? == 1 {
        let own = combat_getter(c, owner)?;
        c.i32(own, 0x110, "combat+0x110")?
    } else {
        0
    };
    if c.i32(data, 0x114, "data+0x114 Lv3SwitchTime")? <= v {
        return Ok(2);
    }
    Ok((c.i32(data, 0x110, "data+0x110 Lv2SwitchTime")? <= v) as i32)
}

/// `DamageReductionToStorages` reduces damage by that percentage against resource storages and halls.
pub fn multipliers(c: &mut impl HitCalls, combat: Ptr, d: i32, t: Ptr) -> R<i32> {
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let cut = c.i32(data, 0x23c, "data+0x23c DamageReductionToStorages")?;
    if cut == 0 || c.get_type(t)? != 0 {
        return Ok(d);
    }
    let td = c.ptr(t, 0x18, "obj+0x18 data")?;
    let storage = c.def_word(td, DEF_STORAGE_MAIN, "BuildingData+0x2f8 Gold / Elixir / Dark Elixir store")? != 0
        || hall_class(c, td)?;
    Ok(if storage { 100i32.wrapping_sub(cut).max(0).wrapping_mul(d) / 100 } else { d })
}

/// The Town Hall, or a Builder Hall with `VillageType` 0 or above.
pub fn hall_class(c: &mut impl Mem, td: Ptr) -> R<bool> {
    Ok(c.def_word(td, DEF_CLASS_72, "BuildingClass+0x72 Town Hall")? != 0
        || c.def_word(td, DEF_CLASS_73, "BuildingClass+0x73 BB Builder Hall")? != 0
            && c.def_word(td, 0x74, "BuildingData+0x74 VillageType")? >= 0)
}

/// `DamagePermilHp`, or with the matching ability the highest value over its levels, as for Monolith Arrow tiers.
pub fn permil_hp(c: &mut impl Mem, data: Ptr, owner: Ptr) -> R<i32> {
    let mods = modifier_lookup(c, owner)?;
    if mods != 0 && immunity_check(c, mods, 0x61)? {
        return priority_max(c, mods, 0x61, 0x3e0);
    }
    c.i32(data, 0x244, "data+0x244 DamagePermilHp")
}

/// Attack damage with its percent modifier, plus `DamagePermilHp` of the target's max HP.
pub(crate) fn shot_damage(c: &mut impl HitCalls, combat: Ptr, owner: Ptr, t: Ptr) -> R<i32> {
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let mut d = damage(c, combat, owner)?;
    let pct = c.i32(combat, 0x4cc, "combat+0x4cc damage percent")?;
    if pct != 100 {
        d = pct.wrapping_mul(d) / 100;
    }
    let permil = permil_hp(c, data, owner)?;
    let thp = if t != 0 { hitpoint_getter(c, t)? } else { 0 };
    if permil > 0 && thp != 0 {
        d = c.i32(thp, 0x1c, "hp+0x1c max hp")?.wrapping_mul(permil) / 1000 + d;
    }
    Ok(d)
}

/// A chain strike that keeps damage skips the ability bonus and the percent modifier.
fn keep_damage(c: &mut impl HitCalls, combat: Ptr, owner: Ptr, t: Ptr) -> R<i32> {
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let d = damage_with(c, combat, owner, true)?;
    let permil = permil_hp(c, data, owner)?;
    let thp = hitpoint_getter(c, t)?;
    Ok(if permil > 0 && thp != 0 { c.i32(thp, 0x1c, "hp+0x1c max hp")?.wrapping_mul(permil) / 1000 + d } else { d })
}

/// The preferred target class and its damage percent, from data or an active ability.
pub(crate) fn class_pair(c: &mut impl Mem, combat: Ptr) -> R<(Ptr, i32)> {
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let (pt, ppct) = (c.ptr(combat, 0x230, "combat+0x230 PreferredTarget")?, c.i32(combat, 0x238, "combat+0x238 percent")?);
    if pt != 0 && ppct != 100 {
        return Ok((pt, ppct));
    }
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let mods = modifier_lookup(c, owner)?;
    if mods != 0 && immunity_check(c, mods, 0x2e)? {
        return extra_damage_target(c, mods);
    }
    let dt = c.ptr(data, 0x228, "data+0x228 DamageMultiplierTarget")?;
    let dp = c.i32(data, 0x230, "data+0x230 DamageMultiplierPercent")?;
    Ok(if dt != 0 { (if dp != 100 { dt } else { 0 }, dp) } else { (0, 100) })
}

/// A character's splash attack, centred on the target, or on the attacker with `SelfAsAoeCenter`.
pub fn area_strike(c: &mut impl AreaCalls, combat: Ptr, t: Ptr) -> R<()> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let self_centre = c.u8(data, 0xdb, "data+0xdb SelfAsAoeCenter")? != 0;
    if t == 0 && !self_centre {
        return Ok(());
    }
    if c.get_type(owner)? != 1 {
        return missing("unsupported building area strike (class pair)");
    }
    let mods = modifier_lookup(c, owner)?;
    let d = shot_damage(c, combat, owner, t)?;
    let (class, class_pct) = class_pair(c, combat)?;
    let hero_pct = if mods != 0 && immunity_check(c, mods, 0x6e)? {
        hero_percent_override(c, mods)?
    } else {
        c.i32(data, 0x240, "data+0x240 hero percent")?
    };
    let at = if self_centre { owner } else { t };
    let ohp = hitpoint_getter(c, owner)?;
    let a = Area {
        src_gid: c.i32(owner, 0x30, "obj+0x30 gid")?, x: x(c, at)?, y: y(c, at)?,
        radius: damage_radius(c, mods, data)?, damage: d, class, class_pct,
        team: c.i32(ohp, 0x14, "hp+0x14 team")?, layer: if t != 0 && flies(c, t)? { 0 } else { 1 },
        mask: (d >> 31 & 0x3c) as u32, push: c.i32(data, 0xe0, "data+0xe0 pushback")?,
        push_time: c.i32(data, 0xe4, "data+0xe4 PushbackTime")?,
        push_limit: c.i32(data, 0xe8, "data+0xe8 PushbackHousingLimit")?,
        hero_pct, src: owner, wall_pct: 100, slow: 0, cone: 0, aim: 0,
        reflect: true, hide_vfx: false,
    };
    area_hit(c, &a)
}

/// Strikes target `t`, including the direct follow-ups of the hit.
pub fn strike(c: &mut impl ProjCalls, combat: Ptr, t: Ptr) -> R<()> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    if !matches!(c.get_type(owner)?, 0 | 1) {
        return missing("unsupported damage of a trap");
    }
    let mut d = if chain_distance(c, combat)? > 0 && keeps_original(c, combat)? {
        keep_damage(c, combat, owner, t)?
    } else {
        shot_damage(c, combat, owner, t)?
    };
    let thp = hitpoint_getter(c, t)?;
    let (class, pct) = class_pair(c, combat)?;
    d = multipliers(c, combat, d, t)?;
    // Applies the preferred-target multiplier. Negative damage on a hero is scaled by its own percentage.
    if prefer_helper(c, class, t)? {
        d = pct.wrapping_mul(d) / 100;
    }
    if d < 0 && is_hero(c, t)? {
        return missing("unsupported hero heal percent");
    }
    if thp == 0 {
        return missing("strike target without a hitpoint component");
    }
    // The target's abilities act inside the hit, as does `ReflectsDamage`.
    let gid = c.i32(owner, 0x30, "obj+0x30 gid")?;
    hit(c, thp, d, gid, owner)?;
    let tc = combat_getter(c, t)?;
    if tc != 0 {
        reflects_damage(c, tc, owner, d)?;
    }
    let mods = modifier_lookup(c, owner)?;
    if mods != 0 {
        ability_on_hit(c, mods, t)?;
    }
    let (stun, slow, pct) = status_values(c, combat)?;
    hit_status(c, t, stun, slow, pct)?;
    if c.u8(data, 0x106, "data+0x106")? != 0 {
        return missing("unsupported hit stun (hp+0x118)");
    }
    let push = c.i32(data, 0xe0, "data+0xe0 pushback")?;
    if push > 0 {
        let at = (x(c, owner)?, y(c, owner)?);
        let time = c.i32(data, 0xe4, "data+0xe4 PushbackTime")?;
        let limit = c.i32(data, 0xe8, "data+0xe8 PushbackHousingLimit")?;
        blast_push(c, t, at, push, time, limit)?;
    }
    Ok(())
}
