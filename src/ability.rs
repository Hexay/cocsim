//! Special-ability component queries (LogicSpecialAbilityComponent at owner +0xd0, abilities list +0x18 count +0x24;
//! each LogicSpecialAbility: +0x10 level data, +0x18 ability data, +0xca active).
use super::mem::{Mem, Ptr, R};

pub(crate) fn abilities(m: &mut impl Mem, comp: Ptr) -> R<Vec<Ptr>> {
    m.ptr_list(comp, 0x18, 0x24, "abilities+0x18 list")
}

pub fn data_has_property(m: &mut impl Mem, data: Ptr, prop: i32) -> R<bool> {
    let word = m.read(data + 0xe0 + 8 * (prop >> 6) as u64, 8, "ability data+0xe0 properties")?;
    Ok(word >> (prop & 0x3f) & 1 != 0)
}

pub fn ability_active_with_property(m: &mut impl Mem, ability: Ptr, prop: i32) -> R<bool> {
    if m.u8(ability, 0xca, "ability+0xca active")? == 0 {
        return Ok(false);
    }
    let data = m.ptr(ability, 0x18, "ability+0x18 data")?;
    data_has_property(m, data, prop)
}

pub fn immunity_check(m: &mut impl Mem, comp: Ptr, prop: i32) -> R<bool> {
    for a in abilities(m, comp)? {
        if ability_active_with_property(m, a, prop)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Only the leading abilities in list order count: the walk stops at the first one with a lower priority than the first
/// match.
fn top_priority(m: &mut impl Mem, comp: Ptr, prop: i32) -> R<Vec<Ptr>> {
    let mut best = i32::MIN;
    let mut out = Vec::new();
    for a in abilities(m, comp)? {
        if !ability_active_with_property(m, a, prop)? {
            continue;
        }
        let level = m.ptr(a, 0x10, "ability+0x10 level data")?;
        let prio = m.i32(level, 0x74, "ability level data+0x74 priority")?;
        if best != i32::MIN && prio < best {
            break;
        }
        if best == i32::MIN {
            best = prio;
        }
        out.push(m.ptr(a, 0x18, "ability+0x18 data")?);
    }
    Ok(out)
}

fn priority_flag(m: &mut impl Mem, comp: Ptr, prop: i32, flag_off: u64) -> R<bool> {
    let mut flag = false;
    for data in top_priority(m, comp, prop)? {
        flag |= m.u8(data, flag_off, "ability data flag")? != 0;
    }
    Ok(flag)
}

/// Fold of ability data word `off` over the priority walk.
fn priority_fold(m: &mut impl Mem, comp: Ptr, prop: i32, off: u64, init: i32, f: fn(i32, i32) -> i32) -> R<i32> {
    let mut v = init;
    for data in top_priority(m, comp, prop)? {
        v = f(v, m.i32(data, off, "ability data word")?);
    }
    Ok(v)
}

pub(crate) fn priority_max(m: &mut impl Mem, comp: Ptr, prop: i32, off: u64) -> R<i32> {
    priority_fold(m, comp, prop, off, 0, i32::max)
}

pub fn chain_override(m: &mut impl Mem, comp: Ptr, off: u64) -> R<i32> {
    priority_max(m, comp, 0x24, off)
}

pub fn chain_flag_override(m: &mut impl Mem, comp: Ptr, off: u64) -> R<bool> {
    priority_flag(m, comp, 0x24, off)
}

pub fn stun_override(m: &mut impl Mem, comp: Ptr) -> R<i32> {
    priority_max(m, comp, 0x3f, 0x5c)
}

pub fn kill_cooldown_override(m: &mut impl Mem, comp: Ptr) -> R<i32> {
    priority_max(m, comp, 0x60, 0x17c)
}

pub fn damage_radius_override(m: &mut impl Mem, comp: Ptr) -> R<i32> {
    priority_max(m, comp, 0x11, 0x24)
}

pub fn damage_radius(m: &mut impl Mem, mods: Ptr, data: Ptr) -> R<i32> {
    if mods != 0 && immunity_check(m, mods, 0x11)? {
        return damage_radius_override(m, mods);
    }
    m.i32(data, 0x2c, "data+0x2c DamageRadius")
}

/// The lowest cooldown of the overriding abilities, `i32::MAX` without one.
pub fn cooldown_override(m: &mut impl Mem, comp: Ptr) -> R<i32> {
    priority_fold(m, comp, 2, 0x54, i32::MAX, i32::min)
}

/// The lowest level wind-up (0 without one), reduced by the lowest cooldown override when that property is also
/// present.
pub fn wind_up_override(m: &mut impl Mem, comp: Ptr) -> R<i32> {
    let a = if top_priority(m, comp, 3)?.is_empty() { 0 } else { priority_fold(m, comp, 3, 0x18, i32::MAX, i32::min)? };
    if top_priority(m, comp, 2)?.is_empty() {
        return Ok(a);
    }
    Ok(a.wrapping_sub(cooldown_override(m, comp)?))
}

/// Returns the overriding slow time and slow strength.
pub fn slow_overrides(m: &mut impl Mem, comp: Ptr) -> R<(i32, i32)> {
    Ok((priority_max(m, comp, 0xc, 0x60)?, priority_max(m, comp, 0xc, 0x64)?))
}

pub fn range_override(m: &mut impl Mem, comp: Ptr) -> R<i32> {
    priority_max(m, comp, 0, 0x10)
}

pub fn min_range_override(m: &mut impl Mem, comp: Ptr) -> R<i32> {
    priority_max(m, comp, 1, 0x14)
}

pub fn timed_num_multi_targets(m: &mut impl Mem, comp: Ptr) -> R<i32> {
    priority_max(m, comp, 0x66, 0x3e8)
}

pub fn multi_targets(m: &mut impl Mem, comp: Ptr) -> R<bool> {
    priority_flag(m, comp, 0x65, 0x3e6)
}

pub fn multi_hits_target(m: &mut impl Mem, comp: Ptr) -> R<bool> {
    priority_flag(m, comp, 0x67, 0x3ec)
}

/// Falls back to a second column when the first is below 1, and returns -10000 when no active ability sets damage.
pub fn ability_damage(m: &mut impl Mem, comp: Ptr) -> R<i32> {
    let mut v = -10000;
    for row in top_priority(m, comp, 4)? {
        let mut d = m.i32(row, 0x20, "ability row+0x20 Damage")?;
        if d < 1 {
            d = m.i32(row, 0x1c, "ability row+0x1c Damage")?;
        }
        v = v.max(d);
    }
    Ok(v)
}

/// Flat damage added to each hit taken.
pub fn damage_taken_add(m: &mut impl Mem, comp: Ptr) -> R<i32> {
    let mut v = 0i32;
    for a in abilities(m, comp)? {
        if ability_active_with_property(m, a, 0x36)? {
            let data = m.ptr(a, 0x18, "ability+0x18 data")?;
            v = v.wrapping_add(m.i32(data, 0x3c0, "ability data+0x3c0 (property 0x36)")?);
        }
    }
    Ok(v)
}

/// Without `all`, abilities that absorb hits to build up a charge are left out.
pub fn shield_percent(m: &mut impl Mem, comp: Ptr, all: bool) -> R<i32> {
    let (mut best, mut v) = (i32::MIN, 0);
    for a in abilities(m, comp)? {
        let data = m.ptr(a, 0x18, "ability+0x18 data")?;
        if !all && m.i32(data, 0x268, "ability data+0x268 AbsorbChargeMax")? >= 1 {
            continue;
        }
        if !ability_active_with_property(m, a, 0x1f)? {
            continue;
        }
        let level = m.ptr(a, 0x10, "ability+0x10 level data")?;
        let prio = m.i32(level, 0x74, "ability level data+0x74 priority")?;
        if best != i32::MIN && prio < best {
            break;
        }
        if best == i32::MIN {
            best = prio;
        }
        v = v.max(m.i32(data, 0x2ac, "ability data+0x2ac ShieldProtectionPercent")?);
    }
    Ok(v)
}

pub fn trap_shield_percent(m: &mut impl Mem, comp: Ptr) -> R<i32> {
    priority_max(m, comp, 0x20, 0x2b0)
}

pub fn blocked_hit_ability(m: &mut impl Mem, comp: Ptr) -> R<bool> {
    for a in abilities(m, comp)? {
        if m.u8(a, 0xca, "ability+0xca active")? != 0 {
            let data = m.ptr(a, 0x18, "ability+0x18 data")?;
            if m.i32(data, 0x268, "ability data+0x268")? >= 1 {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Scaled by 100. A negative value heals (Vampstache).
pub fn self_damage_per_hit(m: &mut impl Mem, comp: Ptr) -> R<i32> {
    let mut v = 0i32;
    for a in abilities(m, comp)? {
        if m.u8(a, 0xca, "ability+0xca active")? != 0 {
            let data = m.ptr(a, 0x18, "ability+0x18 data")?;
            v = v.wrapping_add(m.i32(data, 0x3b4, "ability data+0x3b4 SelfDamagePerHit")?);
        }
    }
    Ok(v)
}

/// Takes the value of the first active ability with the property, else 0.
fn first_word(m: &mut impl Mem, comp: Ptr, prop: i32, off: u64) -> R<i32> {
    for a in abilities(m, comp)? {
        if ability_active_with_property(m, a, prop)? {
            let data = m.ptr(a, 0x18, "ability+0x18 data")?;
            return m.i32(data, off, "ability data LoseHp word");
        }
    }
    Ok(0)
}

/// Returns the extra damage target class and percent, or (0, 0).
pub fn extra_damage_target(m: &mut impl Mem, comp: Ptr) -> R<(Ptr, i32)> {
    for a in abilities(m, comp)? {
        if ability_active_with_property(m, a, 0x2e)? {
            let data = m.ptr(a, 0x18, "ability+0x18 data")?;
            return Ok((m.ptr(data, 0xa0, "ability data+0xa0 ExtraDamageTarget")?,
                       m.i32(data, 0x90, "ability data+0x90 ExtraDamagePercent")?));
        }
    }
    Ok((0, 0))
}

pub fn retarget_after_hit(m: &mut impl Mem, comp: Ptr) -> R<bool> {
    priority_flag(m, comp, 0x41, 0x3a0)
}

pub fn penetrating_range(m: &mut impl Mem, comp: Ptr) -> R<i32> {
    priority_max(m, comp, 0x30, 0x200)
}

pub fn penetrating_radius(m: &mut impl Mem, comp: Ptr) -> R<i32> {
    priority_max(m, comp, 0x30, 0x204)
}

pub fn hero_percent_override(m: &mut impl Mem, comp: Ptr) -> R<i32> {
    first_word(m, comp, 0x6e, 0x40c)
}

pub fn lose_hp_per_tick(m: &mut impl Mem, comp: Ptr) -> R<i32> {
    first_word(m, comp, 0x6b, 0x400)
}

pub fn lose_hp_interval(m: &mut impl Mem, comp: Ptr) -> R<i32> {
    first_word(m, comp, 0x6c, 0x404)
}

pub fn ability_air(m: &mut impl Mem, comp: Ptr) -> R<bool> {
    priority_flag(m, comp, 5, 0x259)
}

pub fn ability_ground(m: &mut impl Mem, comp: Ptr) -> R<bool> {
    priority_flag(m, comp, 6, 0x25a)
}

pub fn fight_with_groups(m: &mut impl Mem, comp: Ptr) -> R<bool> {
    priority_flag(m, comp, 0x26, 0x1b8)
}

/// An active reflecting ability takes precedence over the unit's own flag.
pub fn reflects_damage_flag(m: &mut impl Mem, mods: Ptr, data: Ptr) -> R<bool> {
    if mods != 0 && immunity_check(m, mods, 0x16)? {
        return priority_flag(m, mods, 0x16, 0x25e);
    }
    Ok(m.u8(data, 0x24e, "data+0x24e")? != 0)
}

/// 1 means the movable-character damage overrides apply.
pub fn reflect_behavior(m: &mut impl Mem, comp: Ptr) -> R<i32> {
    first_word(m, comp, 0x1a, 0x2a8)
}

pub fn fixed_targeting(m: &mut impl Mem, comp: Ptr) -> R<bool> {
    priority_flag(m, comp, 0x4d, 0x3cc)
}
