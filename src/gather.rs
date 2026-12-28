//! Gathers the foes a unit or building may target and sorts them into three priority lists. Not used by the simulation
//! yet.
use super::ability::{immunity_check, min_range_override};
use super::gather_insert::{InsertCalls, LIST_A, LIST_B, LIST_C, insert_damaging, insert_healer, list_clear};
use super::gather_key::{G_MOVING_SIMPLE, KeyCalls, gather_key};
use super::mem::{Ptr, R};
use super::object::{can_move, combat_getter, hp_0_test, modifier_lookup, movement_getter};
use super::range::{in_range, reach};
use super::reach_flyer::{ReachCalls, reachable};
use super::target_tests::{cloaked, dashing, disabled, is_hero, is_wall, layer_test, prefers_heroes, sees_cloaked};
use super::vt::{data_type, flies};

pub trait GatherCalls: KeyCalls + InsertCalls + ReachCalls {
    fn candidates(&mut self, combat: Ptr) -> R<Vec<Ptr>>;
    fn damage_0(&mut self, combat: Ptr) -> R<i32>;
    fn immunity_class(&mut self, obj: Ptr) -> R<u32>; // vt+0x1f0
    fn same_room(&mut self, combat: Ptr, obj: Ptr) -> R<bool>;
    /// Whether the source can tell at once that `obj` is a wall; false leaves it to the test.
    fn known_wall(&mut self, obj: Ptr) -> bool;
    fn merge_pass(&mut self, combat: Ptr) -> R<()>;
    fn builder_pass(&mut self, combat: Ptr, old: Ptr) -> R<()>;
}

pub fn damaging(c: &mut impl GatherCalls, combat: Ptr) -> R<bool> {
    if c.damage_0(combat)? > 0 {
        return Ok(true);
    }
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    Ok(c.i32(data, 0x128, "data+0x128 ShockwavePushStrength")? != 0
        || c.i32(data, 0x138, "data+0x138 Damage2")? > 0
        || c.u8(data, 0x1a0, "data+0x1a0 ConsumeDebrisOnSummon")? != 0)
}

fn wall_preference(c: &mut impl GatherCalls, combat: Ptr) -> R<bool> {
    if c.u8(combat, 0x27d, "combat+0x27d")? != 0 {
        return Ok(false);
    }
    let pt = c.ptr(combat, 0x230, "combat+0x230 PreferredTarget")?;
    Ok(pt != 0 && data_type(c, pt)? == 6 && c.u8(pt, 0x71, "PreferredTarget+0x71")? != 0)
}

fn merges(c: &mut impl GatherCalls, combat: Ptr) -> R<bool> {
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let parent = c.ptr(data, 0, "data+0 parent")?;
    Ok(data_type(c, parent)? == 3 && c.def_word(parent, 0x428, "CharacterData+0x428 MergeToCharacter")? != 0)
}

pub fn gather(c: &mut impl GatherCalls, combat: Ptr, slot: u32, old: Ptr, stick: bool) -> R<Ptr> {
    let simple = c.global_u8(G_MOVING_SIMPLE)? != 0;
    let builder = c.ptr(combat, 0x4a0, "combat+0x4a0 builder hut")?;
    let wall_pref = wall_preference(c, combat)?;
    for l in [LIST_C, LIST_B, LIST_A] {
        list_clear(c, combat + l)?;
    }
    c.set_i32(combat, 0x22c, 0, "combat+0x22c candidates")?;
    if merges(c, combat)? {
        c.merge_pass(combat)?;
    }
    let cands = c.candidates(combat)?;
    // The candidate array's capacity doubles until they fit.
    let mut cap = c.i32(combat, 0x228, "combat+0x228 candidate capacity").unwrap_or(0);
    if cap > 0 && cap < cands.len() as i32 {
        while cap < cands.len() as i32 {
            cap *= 2;
        }
        c.set_i32(combat, 0x228, cap, "combat+0x228 candidate capacity")?;
    }
    c.set_i32(combat, 0x22c, cands.len() as i32, "combat+0x22c candidates")?;
    if cands.is_empty() {
        return Ok(0);
    }
    if builder != 0 {
        c.builder_pass(combat, old)?;
        return Ok(0);
    }
    // `consider` takes a wall only with the wall preference or for a pet whose master attacks it
    let no_walls = !wall_pref && c.ptr(combat, 0x498, "combat+0x498 master")? == 0;
    for cand in cands {
        if no_walls && c.known_wall(cand) {
            continue;
        }
        if let Some(r) = consider(c, combat, slot, old, stick, wall_pref, simple, cand)? {
            return Ok(r);
        }
    }
    Ok(0)
}

/// Returns `Some(old)` when the unit sticks to its current building.
#[allow(clippy::too_many_arguments)]
fn consider(c: &mut impl GatherCalls, combat: Ptr, slot: u32, old: Ptr, stick: bool, wall_pref: bool, simple: bool,
            cand: Ptr) -> R<Option<Ptr>> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    if disabled(c, cand)? {
        return Ok(None);
    }
    if cloaked(c, cand)? && damaging(c, combat)? {
        let mods = modifier_lookup(c, owner)?;
        if mods == 0 || !sees_cloaked(c, mods)? {
            return Ok(None);
        }
    }
    if !layer_test(c, combat, cand)? {
        return Ok(None);
    }
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let mask = c.i32(data, 0x26c, "data+0x26c TargetingImmunity")? as u32;
    if mask != 0 && mask & c.immunity_class(cand)? != 0 {
        return Ok(None);
    }
    if c.u8(data, 0x1a0, "data+0x1a0 ConsumeDebrisOnSummon")? != 0 {
        let mov = movement_getter(c, owner)?;
        if mov != 0 && c.u8(mov, 0x19a, "mov+0x19a")? == 0 && !c.same_room(combat, cand)? {
            return Ok(None);
        }
    }
    // Walls count only with a wall preference, or as the master's wall target for a damaging pet.
    if !wall_pref && is_wall(c, cand)? {
        let master = c.ptr(combat, 0x498, "combat+0x498 master")?;
        if master == 0 {
            return Ok(None);
        }
        let mc = combat_getter(c, master)?;
        if c.ptr(mc, 0x28, "master combat+0x28 target")? != cand || !damaging(c, combat)? {
            return Ok(None);
        }
    }
    if c.get_type(cand)? == 1 && !character_ok(c, combat, owner, cand)? {
        return Ok(None);
    }
    let n = c.i32(combat, 0x24, "combat+0x24 slots")?;
    for j in 0..n.max(0) as u32 {
        if j != slot && c.ptr(combat, 0x28 + 8 * j as u64, "combat+0x28 slot target")? == cand {
            return Ok(None);
        }
    }
    let Some(key) = gather_key(c, combat, cand, simple)? else { return Ok(None) };
    // A minimum range or a cone needs the full range test now.
    let mut min = c.i32(data, 0x30, "data+0x30 MinAttackRange")?;
    let mods = modifier_lookup(c, owner)?;
    if mods != 0 && immunity_check(c, mods, 1)? {
        min = min_range_override(c, mods)?;
    }
    if (min > 0 || c.i32(data, 0x134, "data+0x134 TargetingConeAngle")? >= 1) && !in_range(c, combat, cand, 100)? {
        return Ok(None);
    }
    if damaging(c, combat)? {
        if cand == old && stick && c.get_type(old)? == 0 {
            return Ok(Some(old));
        }
        insert_damaging(c, combat, cand, key)?;
    } else if cand != owner && hp_0_test(c, cand)? {
        insert_healer(c, combat, cand, key)?;
    }
    Ok(None)
}

fn moving(c: &mut impl GatherCalls, owner: Ptr) -> R<bool> {
    let mov = movement_getter(c, owner)?;
    Ok(mov != 0 && c.i32(mov, 0xa0, "mov+0xa0 base speed")? >= 1)
}

/// Extra reach and map edge tests that depend on whether the attacker and the candidate fly.
pub fn char_filter(c: &mut impl GatherCalls, combat: Ptr, t: Ptr) -> R<bool> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    if flies(c, t)? && moving(c, owner)? && !flies(c, owner)? {
        let out = |v: i32| if v < 0 { v } else if v > 0x6400 { v - 0x6400 } else { 0 };
        let (dx, dy) = (out(c.i32(t, 0x20, "obj+0x20 x")?), out(c.i32(t, 0x24, "obj+0x24 y")?));
        if dx != 0 || dy != 0 {
            let mov = movement_getter(c, owner)?;
            let r = reach(c, mov, t)?;
            if (r.wrapping_mul(r) as u32) < dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) as u32 {
                return Ok(false);
            }
        }
        let mov = movement_getter(c, owner)?;
        return reachable(c, mov, t);
    }
    if flies(c, owner)? && moving(c, owner)? {
        let mov = movement_getter(c, owner)?;
        return reachable(c, mov, t);
    }
    Ok(true)
}

/// Rejects characters that are still landing or spawning, being force moved or dashing, and most out of range
/// burrowers.
fn character_ok(c: &mut impl GatherCalls, combat: Ptr, owner: Ptr, cand: Ptr) -> R<bool> {
    if c.i32(cand, 0x144, "char+0x144")? > 0 || c.i32(cand, 0x148, "char+0x148")? > 0 {
        return Ok(false);
    }
    let cc = combat_getter(c, cand)?;
    if cc != 0 && (c.i32(cc, 0x278, "combat+0x278")? > 0 || c.ptr(cc, 0x4a0, "combat+0x4a0")? != 0) {
        return Ok(false);
    }
    if dashing(c, cand)? || !char_filter(c, combat, cand)? {
        return Ok(false);
    }
    if can_move(c, combat)? {
        let mc = movement_getter(c, cand)?;
        if mc != 0 && c.u8(mc, 0x19c, "mov+0x19c")? != 0 {
            let om = movement_getter(c, owner)?;
            if !flies(c, owner)?
                && c.u8(om, 0x198, "mov+0x198")? == 0
                && c.u8(om, 0x19a, "mov+0x19a")? == 0
                && !in_range(c, combat, cand, 100)?
                && (!is_hero(c, cand)? || !prefers_heroes(c, combat)?)
            {
                return Ok(false);
            }
        }
    }
    Ok(true)
}
