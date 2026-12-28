//! The three priority target lists and which one a gathered candidate joins, for attackers and healers.
use super::ability::immunity_check;
use super::bucket::{BucketCalls, bucket, prefer_master, prefers_heroes_now};
use super::mem::{Mem, Ptr, R};
use super::object::{combat_getter, hitpoint_getter, movement_getter, modifier_lookup};
use super::range::reach;
use super::target_tests::preferred_target;
use super::vt::flies;

pub const LIST_A: u64 = 0xb0;
pub const LIST_B: u64 = 0xd0;
pub const LIST_C: u64 = 0xf0;
const G_CHAR_VS_CHAR_RADIUS: u64 = 0x274;

pub trait InsertCalls: BucketCalls {
    fn master_alive(&mut self, master: Ptr) -> R<bool>; // master vt+0x118
    fn pet_key(&mut self, flies: bool, cand: Ptr, master: Ptr) -> R<i32>;
    fn first_projectile_pulls(&mut self, combat: Ptr, alt: bool) -> R<bool>;
    fn pull_slot(&mut self, cand: Ptr) -> R<bool>; // candidate vt+0xd8
    fn ability_projectile_pulls(&mut self, mods: Ptr) -> R<bool> {
        let _ = mods;
        super::mem::missing("unsupported ability projectile")
    }
}

pub fn list_clear(m: &mut impl Mem, list: Ptr) -> R<()> {
    let cap = m.i32(list, 0x18, "list+0x18 capacity")?;
    for i in 0..cap.max(0) as u64 {
        let e = m.ptr(list, 0, "list+0 entries")?;
        m.write(e + 8 * i, 8, 0, "list entry")?;
        let k = m.ptr(list, 8, "list+8 keys")?;
        m.write(k + 4 * i, 4, i32::MAX as u32 as u64, "list key")?;
    }
    m.set_i32(list, 0x14, 0, "list+0x14 count")
}

/// Keeps the list sorted by key, with equal keys in gather order. The last entry falls off a full list.
pub fn list_insert(m: &mut impl Mem, list: Ptr, obj: Ptr, key: i32) -> R<()> {
    let cap = m.i32(list, 0x18, "list+0x18 capacity")? as i64;
    let keys = m.ptr(list, 8, "list+8 keys")?;
    let mut at = None;
    for i in 0..cap.max(0) {
        if m.i32(keys, 4 * i as u64, "list key")? > key {
            at = Some(i);
            break;
        }
    }
    let Some(at) = at else { return Ok(()) };
    let ents = m.ptr(list, 0, "list+0 entries")?;
    let mut j = cap - 1;
    while j > at {
        let k = m.i32(keys, 4 * (j - 1) as u64, "list key")?;
        let e = m.ptr(ents, 8 * (j - 1) as u64, "list entry")?;
        m.set_i32(keys, 4 * j as u64, k, "list key")?;
        m.write(ents + 8 * j as u64, 8, e, "list entry")?;
        j -= 1;
    }
    m.set_i32(keys, 4 * at as u64, key, "list key")?;
    m.write(ents + 8 * at as u64, 8, obj, "list entry")?;
    let n = m.i32(list, 0x14, "list+0x14 count")?;
    if n < cap as i32 {
        m.set_i32(list, 0x14, n + 1, "list+0x14 count")?;
    }
    Ok(())
}

/// The character against character alert radius, in the same units as the key.
fn alert_radius(m: &mut impl Mem, combat: Ptr) -> R<i32> {
    let g = m.global_i32(G_CHAR_VS_CHAR_RADIUS)?;
    let owner = m.ptr(combat, 8, "combat+0x8 owner")?;
    let coarse = m.global_u8(0x309)? == 0
        || (m.global_u8(0x30a)? != 0 && movement_getter(m, owner)? != 0);
    Ok(if coarse { (if g < 0 { g + 0x1ff } else { g }) >> 9 } else { g })
}

/// An enemy character inside the alert radius and not patrolling (mov +0x19d).
fn close_char(m: &mut impl Mem, combat: Ptr, cand: Ptr, key: i32) -> R<bool> {
    if m.get_type(cand)? != 1 {
        return Ok(false);
    }
    let mc = movement_getter(m, cand)?;
    let r = alert_radius(m, combat)?;
    Ok(mc != 0 && r.wrapping_mul(r) > key && m.u8(mc, 0x19d, "mov+0x19d patrol")? == 0)
}

pub fn insert_damaging(c: &mut impl InsertCalls, combat: Ptr, cand: Ptr, key: i32) -> R<()> {
    let master = c.ptr(combat, 0x498, "combat+0x498 master")?;
    if master != 0 && c.master_alive(master)? {
        let list = pet_list(c, combat, cand, key)?;
        let mc = combat_getter(c, master)?;
        if c.ptr(mc, 0x28, "master combat+0x28 target")? == cand {
            return list_insert(c, combat + list, cand, 0);
        }
        let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
        let mov = movement_getter(c, owner)?;
        let r = reach(c, mov, cand)?.wrapping_add(c.i32(combat, 0x32c, "combat+0x32c leash")?);
        let fl = flies(c, owner)?;
        let d = c.pet_key(fl, cand, master)?;
        let list = if r.wrapping_mul(r) < d { LIST_C } else { list };
        return list_insert(c, combat + list, cand, d);
    }
    let list = if master != 0 { bucket(c, combat, cand)? } else { plain_list(c, combat, cand, key)? };
    list_insert(c, combat + list, cand, key)
}

/// The list for a pet with a living master, before the master target and leash tests.
fn pet_list(c: &mut impl InsertCalls, combat: Ptr, cand: Ptr, key: i32) -> R<u64> {
    let mut by_bucket = preferred_target(c, combat)? != 0 || prefers_heroes_now(c, combat)?;
    if !by_bucket && prefer_master(c, combat)? {
        by_bucket = true;
    }
    if !by_bucket {
        let alert = c.i32(combat, 0x23c, "combat+0x23c alert")?;
        return Ok(if alert >= 1 && close_char(c, combat, cand, key)? { LIST_A } else { LIST_B });
    }
    let l = bucket(c, combat, cand)?;
    if prefer_master(c, combat)? && (prefers_heroes_now(c, combat)? || preferred_target(c, combat)? != 0) {
        return Ok(l);
    }
    Ok(if l == LIST_B { LIST_A } else { LIST_B })
}

fn plain_list(c: &mut impl InsertCalls, combat: Ptr, cand: Ptr, key: i32) -> R<u64> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let mods = modifier_lookup(c, owner)?;
    let pulls = if mods != 0 && immunity_check(c, mods, 9)? {
        c.ability_projectile_pulls(mods)?
    } else {
        let bits = c.i32(combat, 0x2ac, "combat+0x2ac alt-range bits")? as u32;
        let alt = bits != 0 && {
            let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
            let level = c.ptr(owner, 8, "obj+0x8 level")?;
            bits >> (super::range::level_index(c, level)? & 31) & 1 != 0
        };
        c.first_projectile_pulls(combat, alt)?
    };
    if pulls {
        return Ok(if c.pull_slot(cand)? { LIST_C } else { LIST_B });
    }
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let retaliate = c.get_type(owner)? == 1 && {
        let odata = c.ptr(owner, 0x18, "obj+0x18 data")?;
        c.def_word(odata, 0x420, "CharacterData+0x420 ForceRetaliation")? != 0
    };
    let pt = preferred_target(c, combat)?;
    let to_bucket = if pt != 0 { !retaliate } else { !retaliate && prefers_heroes_now(c, combat)? };
    if to_bucket {
        return bucket(c, combat, cand);
    }
    let alert = c.i32(combat, 0x23c, "combat+0x23c alert")?;
    if (pt != 0 || retaliate || alert >= 1) && close_char(c, combat, cand, key)? {
        return Ok(if alert >= 1 { LIST_A } else { LIST_B });
    }
    if retaliate { bucket(c, combat, cand) } else { Ok(LIST_C) }
}

/// A hurt or recently hit team mate goes in list B, others in list C.
pub fn insert_healer(m: &mut impl Mem, combat: Ptr, cand: Ptr, key: i32) -> R<()> {
    let hp = hitpoint_getter(m, cand)?;
    let hurt = hp != 0
        && (m.i32(hp, 0x20, "hitpoint+0x20 hp")? != m.i32(hp, 0x1c, "hitpoint+0x1c max hp")?
            || m.i32(hp, 0x2c, "hitpoint+0x2c since hit")? < 0x1e);
    list_insert(m, combat + if hurt { LIST_B } else { LIST_C }, cand, key)
}
