//! A builder's target gathering: its own hut and the hurt, repairable buildings within the hut's reach.
use super::gather::{GatherCalls, damaging};
use super::gather_insert::{LIST_B, LIST_C, list_insert};
use super::mem::{Ptr, R};
use super::object::{combat_getter, hitpoint_getter, hp_0_test, modifier_lookup};
use super::range::{attack_range, d2_key};
use super::target_tests::{cloaked, disabled, is_wall, layer_test, sees_cloaked};
use super::vt::dist2;

/// globals +0x630 ALLOW_REPAIR_AFTER_DAMAGE_TICKS.
const G_REPAIR_AFTER_DAMAGE: u64 = 0x630;

/// Whether the candidate is hurt and repairable.
fn repairable(c: &mut impl GatherCalls, combat: Ptr, owner: Ptr, cand: Ptr, after: i32) -> R<bool> {
    if disabled(c, cand)? {
        return Ok(false);
    }
    if cloaked(c, cand)? && damaging(c, combat)? {
        let mods = modifier_lookup(c, owner)?;
        if mods == 0 || !sees_cloaked(c, mods)? {
            return Ok(false);
        }
    }
    if !layer_test(c, combat, cand)? || c.get_type(cand)? == 1 || cand == owner || !hp_0_test(c, cand)?
        || is_wall(c, cand)? || cloaked(c, cand)? {
        return Ok(false);
    }
    let hp = hitpoint_getter(c, cand)?;
    // Hit too recently to repair.
    if hp == 0 || c.i32(hp, 0x2c, "hitpoint+0x2c ticks since hit")? < after {
        return Ok(false);
    }
    Ok(c.i32(hp, 0x20, "hitpoint+0x20 hp")? != c.i32(hp, 0x1c, "hitpoint+0x1c max hp")?)
}

/// The reach is the hut's weapon range, or for a character owner its own reach value.
fn in_hut_reach(c: &mut impl GatherCalls, owner: Ptr, hut: Ptr, cand: Ptr) -> R<bool> {
    let hc = combat_getter(c, hut)?;
    let (d, r) = if hc != 0 {
        (d2_key(c, hc, cand)?, attack_range(c, hc, Some(0), false)?)
    } else if c.get_type(owner)? == 1 {
        let data = c.ptr(owner, 0x18, "obj+0x18 data")?;
        (dist2(c, hut, cand)?, c.def_word(data, 0x438, "CharacterData+0x438")? as i32)
    } else {
        return Ok(false);
    };
    Ok(d <= r.wrapping_mul(r))
}

pub fn builder_pass(c: &mut impl GatherCalls, combat: Ptr, cands: &[Ptr]) -> R<()> {
    let after = c.global_i32(G_REPAIR_AFTER_DAMAGE)?;
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let hut = c.ptr(combat, 0x4a0, "combat+0x4a0 builder hut")?;
    for &cand in cands {
        if !repairable(c, combat, owner, cand, after)? {
            continue;
        }
        let list = if cand == hut {
            LIST_B
        } else if in_hut_reach(c, owner, hut, cand)? {
            LIST_C
        } else {
            continue;
        };
        let key = d2_key(c, combat, cand)?;
        list_insert(c, combat + list, cand, key)?;
    }
    Ok(())
}
