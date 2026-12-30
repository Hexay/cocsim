//! Candidate tests for target gathering: layer, cloak, dash, disabled, wall and ability queries.
use super::ability::{data_has_property, immunity_check};
use super::mem::{DEF_CLASS_71, Mem, Ptr, R};
use super::object::{combat_getter, modifier_lookup};
use super::range::level_index;
use super::vt::{data_type, flies};

fn abilities(m: &mut impl Mem, comp: Ptr) -> R<Vec<Ptr>> {
    m.ptr_list(comp, 0x18, 0x24, "abilities+0x18 list")
}

fn active(m: &mut impl Mem, a: Ptr, prop: i32) -> R<bool> {
    if m.u8(a, 0xca, "ability+0xca active")? == 0 {
        return Ok(false);
    }
    let data = m.ptr(a, 0x18, "ability+0x18 data")?;
    data_has_property(m, data, prop)
}

/// OR of the ability data byte at `off` over all abilities active with `prop`.
fn any_flag(m: &mut impl Mem, comp: Ptr, prop: i32, off: u64) -> R<bool> {
    let mut v = false;
    for a in abilities(m, comp)? {
        if active(m, a, prop)? {
            let data = m.ptr(a, 0x18, "ability+0x18 data")?;
            v |= m.u8(data, off, "ability data flag")? != 0;
        }
    }
    Ok(v)
}

/// Like `any_flag`, but walking the abilities by priority.
fn priority_flag(m: &mut impl Mem, comp: Ptr, prop: i32, off: u64) -> R<bool> {
    let (mut best, mut v) = (i32::MIN, false);
    for a in abilities(m, comp)? {
        if !active(m, a, prop)? {
            continue;
        }
        let level = m.ptr(a, 0x10, "ability+0x10 level data")?;
        let prio = m.i32(level, 0x74, "ability level data+0x74 priority")?;
        if best != i32::MIN && prio < best {
            return Ok(v);
        }
        if best == i32::MIN {
            best = prio;
        }
        let data = m.ptr(a, 0x18, "ability+0x18 data")?;
        v |= m.u8(data, off, "ability data flag")? != 0;
    }
    Ok(v)
}

pub fn prefer_heroes_override(m: &mut impl Mem, comp: Ptr) -> R<bool> {
    any_flag(m, comp, 0x6d, 0x408)
}

/// True if an ability lets a damaging unit pick cloaked objects.
pub fn sees_cloaked(m: &mut impl Mem, comp: Ptr) -> R<bool> {
    priority_flag(m, comp, 100, 0x3e5)
}

pub fn ability_preferred_target(m: &mut impl Mem, comp: Ptr) -> R<Ptr> {
    for a in abilities(m, comp)? {
        if active(m, a, 0x12)? {
            let data = m.ptr(a, 0x18, "ability+0x18 data")?;
            return m.ptr(data, 0x40, "ability data+0x40 PreferredTarget");
        }
    }
    Ok(0)
}

/// `PreferredTarget`, overridden by an ability.
pub fn preferred_target(m: &mut impl Mem, combat: Ptr) -> R<Ptr> {
    let pt = m.ptr(combat, 0x230, "combat+0x230 PreferredTarget")?;
    let owner = m.ptr(combat, 8, "combat+0x8 owner")?;
    let mods = modifier_lookup(m, owner)?;
    if mods != 0 && immunity_check(m, mods, 0x12)? {
        return ability_preferred_target(m, mods);
    }
    Ok(pt)
}

/// Cloaked by an ability or by an active Invisibility pulse.
pub fn cloaked(m: &mut impl Mem, obj: Ptr) -> R<bool> {
    if ability_cloaked(m, obj)? {
        return Ok(true);
    }
    // A missing invisibility field reads as not invisible.
    Ok(m.i32(obj, 0x110, "obj+0x110 invisible").unwrap_or(0) > 0)
}

fn ability_cloaked(m: &mut impl Mem, obj: Ptr) -> R<bool> {
    let mods = modifier_lookup(m, obj)?;
    if mods == 0 || !immunity_check(m, mods, 0x27)? {
        return Ok(false);
    }
    for a in abilities(m, mods)? {
        if active(m, a, 0x27)? {
            let data = m.ptr(a, 0x18, "ability+0x18 data")?;
            if m.u8(data, 0x2b9, "ability data+0x2b9 invisible")? != 0 {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

pub fn dashing(m: &mut impl Mem, obj: Ptr) -> R<bool> {
    let mods = modifier_lookup(m, obj)?;
    Ok(mods != 0 && immunity_check(m, mods, 0x5e)?)
}

/// Only buildings can be disabled.
pub fn disabled(m: &mut impl Mem, obj: Ptr) -> R<bool> {
    if m.get_type(obj)? == 1 {
        return Ok(false);
    }
    Ok(m.u8(obj, 0x167, "building+0x167 disabled")? != 0)
}

pub fn is_wall(m: &mut impl Mem, obj: Ptr) -> R<bool> {
    if let Some(p) = m.placed(obj) {
        return Ok(p.size.wall);
    }
    if m.get_type(obj)? == 1 {
        return Ok(false);
    }
    let data = m.ptr(obj, 0x18, "obj+0x18 data")?;
    Ok(m.def_word(data, DEF_CLASS_71, "BuildingClass+0x71")? != 0)
}

pub fn is_hero(m: &mut impl Mem, obj: Ptr) -> R<bool> {
    let data = m.ptr(obj, 0x18, "obj+0x18 data")?;
    Ok(data_type(m, data)? == 0x1b)
}

pub fn prefers_heroes(m: &mut impl Mem, combat: Ptr) -> R<bool> {
    let owner = m.ptr(combat, 8, "combat+0x8 owner")?;
    let mods = modifier_lookup(m, owner)?;
    if mods == 0 || !immunity_check(m, mods, 0x6d)? {
        let data = m.ptr(combat, 0x18, "combat+0x18 data")?;
        return Ok(m.u8(data, 0x249, "data+0x249 PreferHeroes")? != 0);
    }
    prefer_heroes_override(m, mods)
}

/// vt+0x178: the object's combat data +0xd5 is set.
pub fn hits_both_layers(m: &mut impl Mem, t: Ptr) -> R<bool> {
    let tc = combat_getter(m, t)?;
    if tc == 0 {
        return Ok(false);
    }
    let d = m.ptr(tc, 0x18, "combat+0x18 data")?;
    Ok(m.u8(d, 0xd5, "target data+0xd5")? != 0)
}

/// Whether `combat` can hit the layer `t` is on, allowing for alternate mode columns and ability overrides.
pub fn layer_test(m: &mut impl Mem, combat: Ptr, t: Ptr) -> R<bool> {
    let fl = flies(m, t)?;
    let both = hits_both_layers(m, t)?;
    let bits = m.i32(combat, 0x2ac, "combat+0x2ac alt-range bits")? as u32;
    let alt = bits != 0 && {
        let owner = m.ptr(combat, 8, "combat+0x8 owner")?;
        let level = m.ptr(owner, 8, "obj+0x8 level")?;
        bits & 1u32.wrapping_shl(level_index(m, level)? as u32) != 0
    };
    let data = m.ptr(combat, 0x18, "combat+0x18 data")?;
    let col = |base: u64| base + if alt { 6 } else { 0 };
    let owner = m.ptr(combat, 8, "combat+0x8 owner")?;
    let mods = modifier_lookup(m, owner)?;
    let multi = if mods != 0 && immunity_check(m, mods, 0x65)? {
        crate::ability::multi_targets(m, mods)?
    } else {
        m.u8(data, col(0xd3), "data+0xd3 MultiTargets")? != 0
    };
    if multi {
        return Ok(true);
    }
    let mut air = m.u8(data, col(0xd1), "data+0xd1 AirTargets")? != 0;
    if mods != 0 && immunity_check(m, mods, 5)? {
        air |= crate::ability::ability_air(m, mods)?;
    }
    if !(both || air || !fl) {
        return Ok(false);
    }
    let mut ground = m.u8(data, col(0xd2), "data+0xd2 GroundTargets")? != 0;
    if mods != 0 && immunity_check(m, mods, 6)? {
        ground |= crate::ability::ability_ground(m, mods)?;
    }
    Ok(both || ground || fl)
}
