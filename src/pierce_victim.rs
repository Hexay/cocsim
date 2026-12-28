//! What a piercing projectile does to each victim: ejection, group hit limits, damage reduction and push.
use super::ability::{ability_active_with_property, immunity_check, shield_percent};
use super::fire_aim::set_length;
use super::hit::{HitCalls, hit};
use super::leap::{DATA_HOUSING, leap_start};
use super::mem::{Mem, Ptr, R};
use super::object::{combat_getter, hitpoint_getter, modifier_lookup, movement_getter};
use super::pierce_geom::V;
use super::projectile_land::ProjCalls;
use super::step::DEF_SIEGE;
use super::target_tests::is_hero;
use super::run_list::grow_words;

pub const PUSH: u64 = 0x178;

pub fn pair(c: &mut impl Mem, p: Ptr, off: u64, what: &str) -> R<V> {
    Ok((c.i32(p, off, what)?, c.i32(p, off + 4, what)?))
}

pub fn set_pair(c: &mut impl Mem, p: Ptr, off: u64, v: V, what: &str) -> R<()> {
    c.set_i32(p, off, v.0, what)?;
    c.set_i32(p, off + 4, v.1, what)
}

/// A 31-bit hash of the object's seed plus `salt`, with no stored state.
pub fn stateless_hash(c: &mut impl Mem, obj: Ptr, salt: i32) -> R<u32> {
    Ok(seed_hash(c.i32(obj, 0x114, "obj+0x114 seed")? as u32, salt))
}

pub fn seed_hash(seed: u32, salt: i32) -> u32 {
    let mut v = seed.wrapping_add(salt as u32);
    if v == 0 {
        v = u32::MAX;
    }
    v ^= v << 14;
    v ^= ((v as i32) >> 16) as u32;
    (v ^ v << 5) & 0x7fff_ffff
}

/// The smallest positive group hit limit among the unit's top-priority abilities, or 0 without a group or abilities.
pub fn pierce_group_limit(c: &mut impl Mem, obj: Ptr) -> R<i32> {
    if c.i32(obj, 0x1f0, "char+0x1f0 group")? < 0 {
        return Ok(0);
    }
    let mods = modifier_lookup(c, obj)?;
    if mods == 0 {
        return Ok(0);
    }
    let (mut best, mut v) = (i32::MIN, 0);
    for a in c.ptr_list(mods, 0x18, 0x24, "abilities+0x18 list")? {
        if !ability_active_with_property(c, a, 0x77)? {
            continue;
        }
        let level = c.ptr(a, 0x10, "ability+0x10 level data")?;
        let prio = c.i32(level, 0x74, "ability level data+0x74 priority")?;
        if best != i32::MIN && prio < best {
            return Ok(v);
        }
        if best == i32::MIN {
            best = prio;
        }
        let data = c.ptr(a, 0x18, "ability+0x18 data")?;
        let lim = c.i32(data, 0x2b4, "ability data+0x2b4 pierce group limit")?;
        if lim > 0 {
            v = if v != 0 && v <= lim { v } else { lim };
        }
    }
    Ok(v)
}

/// Index of `group` in the id list {+0x130 data, +0x13c count}.
pub fn group_index(c: &mut impl ProjCalls, p: Ptr, group: i32) -> R<Option<u64>> {
    let n = c.i32(p, 0x13c, "proj+0x13c group count")?;
    let ids = c.ptr(p, 0x130, "proj+0x130 group ids")?;
    for i in 0..n.max(0) as u64 {
        if c.i32(ids, 4 * i, "proj+0x130 group id")? == group {
            return Ok(Some(i));
        }
    }
    Ok(None)
}

/// The hit count of group slot `i` (+0x140 data).
pub fn group_hits(c: &mut impl ProjCalls, p: Ptr, i: u64) -> R<i32> {
    let hits = c.ptr(p, 0x140, "proj+0x140 group hits")?;
    c.i32(hits, 4 * i, "proj+0x140 group hits")
}

/// Appends to the projectile's array {data +0, capacity +8, count +0xc} at +`off`.
fn push_i32(c: &mut impl ProjCalls, p: Ptr, off: u64, v: i32, what: &str) -> R<()> {
    let n = c.i32(p, off + 0xc, what)?;
    if n == c.i32(p, off + 8, what)? {
        grow_words(c, p, off, n, what)?;
    }
    let data = c.ptr(p, off, what)?;
    c.set_i32(data, 4 * n as u64, v, what)?;
    c.set_i32(p, off + 0xc, n + 1, what)
}

pub fn count_group(c: &mut impl ProjCalls, p: Ptr, group: i32) -> R<()> {
    if let Some(i) = group_index(c, p, group)? {
        let n = group_hits(c, p, i)?;
        let hits = c.ptr(p, 0x140, "proj+0x140 group hits")?;
        return c.set_i32(hits, 4 * i, n.wrapping_add(1), "proj+0x140 group hits");
    }
    push_i32(c, p, 0x130, group, "proj+0x130 group ids")?;
    push_i32(c, p, 0x140, 1, "proj+0x140 group hits")
}

/// The largest of the active damage reductions, including shield abilities.
pub fn reduction(c: &mut impl HitCalls, hp: Ptr) -> R<i32> {
    let r = super::hit_reduce::reduction_list(c, hp)?;
    let owner = c.ptr(hp, 8, "hp+0x8 owner")?;
    let mods = modifier_lookup(c, owner)?;
    if mods != 0 && immunity_check(c, mods, 0x1f)? {
        return Ok(r.max(shield_percent(c, mods, true)?));
    }
    Ok(r)
}

/// Throws the unit off the map and kills it. Returns false for flyers, heroes, siege machines and units that cannot be
/// ejected.
pub fn eject(c: &mut impl HitCalls, obj: Ptr, v: V) -> R<bool> {
    if c.u8(obj, 0x190, "char+0x190 flying")? != 0 {
        return Ok(false);
    }
    let data = c.ptr(obj, 0x18, "obj+0x18 data")?;
    if c.def_word(data, 0x127, "CharacterData+0x127 CantBeEjected")? != 0
        || c.def_word(data, DEF_SIEGE, "CharacterData vt+0xc0 siege")? != 0 || is_hero(c, obj)? {
        return Ok(false);
    }
    set_pair(c, obj, 0x184, v, "char+0x184 eject vector")?;
    c.write(obj + 0x18c, 1, 1, "char+0x18c ejected")?;
    let hp = hitpoint_getter(c, obj)?;
    lethal_hit(c, hp)?;
    Ok(true)
}

/// Clears all damage reductions and deals the unit's max HP.
pub fn lethal_hit(c: &mut impl HitCalls, hp: Ptr) -> R<()> {
    for off in [0x74, 0x84, 0x94] {
        c.set_i32(hp, off, 0, "no hp+0x68 lists to clear")?;
    }
    let owner = c.ptr(hp, 8, "hp+0x8 owner")?;
    let combat = combat_getter(c, owner)?;
    if combat != 0 && (c.i32(combat, 0x278, "combat+0x278")? > 0 || c.ptr(combat, 0x4a0, "combat+0x4a0")? != 0) {
        c.set_i32(combat, 0x278, 0, "no combat+0x278 untargetable word")?;
        c.write(combat + 0x27c, 1, 0, "combat+0x27c surfaced")?;
    }
    let max = c.i32(hp, 0x1c, "hp+0x1c max hp")?;
    hit(c, hp, max, 0, 0)
}

/// A victim within the projectile's housing limit (0 means any) that can move is pushed along the shot's step.
pub fn push(c: &mut impl ProjCalls, p: Ptr, obj: Ptr, force: bool) -> R<()> {
    let limit = c.i32(p, 0x1f4, "proj+0x1f4 push housing limit")?;
    if limit != 0 {
        let data = c.ptr(obj, 0x18, "obj+0x18 data")?;
        let level = c.i32(obj, 0x140, "obj+0x140 level")?;
        if limit < c.level_word(data, DATA_HOUSING, level, "CharacterData HousingSpace")? as i32 {
            return Ok(());
        }
    }
    let mov = movement_getter(c, obj)?;
    if mov == 0 {
        return Ok(());
    }
    let len = c.i32(p, 0x1ec, "proj+0x1ec push")?;
    let v = set_length(pair(c, p, PUSH, "proj+0x178 push vector")?, len);
    set_pair(c, p, PUSH, v, "proj+0x178 push vector")?;
    let t = match c.i32(p, 0x1f0, "proj+0x1f0 push time")? {
        0 => len,
        t => t,
    };
    leap_start(c, mov, v, t, force).map(|_| ())
}
