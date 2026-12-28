//! What a hit loses before reaching hit points: damage reductions, shields and full blocks.
use super::ability::{immunity_check, shield_percent, trap_shield_percent};
use super::hit::HitCalls;
use super::mem::{Ptr, R};
use super::object::modifier_lookup;

pub(super) fn reduction_list(c: &mut impl HitCalls, hp: Ptr) -> R<i32> {
    let queued = c.reduction_queued(hp);
    if c.i32(hp, 0x74, "hp+0x74 reduction count")? < 1 {
        return Ok(queued);
    }
    Ok(c.reduction_max(hp)?.max(queued))
}

/// Applies damage reductions and ability shields. Absorbing shields count only when `all` is set.
pub(super) fn reduce(c: &mut impl HitCalls, hp: Ptr, mut dmg: i32, src: Ptr, all: bool) -> R<i32> {
    let mut r = reduction_list(c, hp)?;
    let owner = c.ptr(hp, 8, "hp+0x8 owner")?;
    let mods = modifier_lookup(c, owner)?;
    if mods != 0 && immunity_check(c, mods, 0x1f)? {
        r = r.max(shield_percent(c, mods, all)?);
    }
    if dmg > 0 && r > 0 {
        dmg = (100 - r.min(100)).wrapping_mul(dmg) / 100;
    }
    if src != 0 && c.get_type(src)? == 4 && mods != 0 && immunity_check(c, mods, 0x20)? {
        let t = trap_shield_percent(c, mods)?;
        if t > 0 {
            dmg = (100 - t.min(100)).wrapping_mul(dmg) / 100;
        }
    }
    Ok(dmg)
}

pub(super) fn full_block(c: &mut impl HitCalls, hp: Ptr) -> R<bool> {
    let owner = c.ptr(hp, 8, "hp+0x8 owner")?;
    let mods = modifier_lookup(c, owner)?;
    let shield = if mods != 0 && immunity_check(c, mods, 0x1f)? { shield_percent(c, mods, true)? } else { 0 };
    if shield < 1 && reduction_list(c, hp)? < 1 {
        return Ok(false);
    }
    Ok(reduction_list(c, hp)?.max(shield) > 99)
}
