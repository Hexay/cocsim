//! Per sub-step upkeep of active abilities: troop release, healing, combat boosts, max HP increases and the dash scan.
use super::ability::data_has_property;
use super::ability_activate::{lv_i32, lv_u8};
use super::ability_arrow::ArrowCalls;
use super::ability_spawn::damage_spawn_release;
use super::boost_aura::apply_boost;
use super::extra_health::{Boost, max_hp_boost};
use super::hit::{HP, HitCalls, REVIVED, hit};
use super::mem::{Mem, Ptr, R};
use super::mover::MoveCalls;
use super::object::modifier_lookup;
use super::attach_follow::attach_follow;

pub fn ability_subtick_boost(c: &mut (impl HitCalls + ArrowCalls + MoveCalls), owner: Ptr, logic: bool) -> R<()> {
    if c.u8(owner, 0x36, "obj+0x36 component bits")? >> 3 & 1 == 0 {
        return Ok(());
    }
    let comp = modifier_lookup(c, owner)?;
    if comp == 0 {
        return Ok(());
    }
    for ab in c.ptr_list(comp, 0x18, 0x24, "abilities+0x18 list")? {
        if ab != 0 && updates(c, ab)? && !c.ability_tick_update(ab)? {
            update(c, ab, logic)?;
        }
    }
    Ok(())
}

/// A character that is held does not update its abilities unless the level data allows it.
pub fn updates(c: &mut impl Mem, ab: Ptr) -> R<bool> {
    let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
    if c.get_type(owner)? != 1 || c.u8(owner, 0x194, "char+0x194")? == 0 {
        return Ok(true);
    }
    Ok(lv_u8(c, ab, 0x2c8)? != 0 || c.u8(owner, 0x195, "char+0x195")? != 0)
}

/// Reads back the pending flags the activation gates leave. Not modelled: the sub-step that ends the delay.
fn update(c: &mut (impl HitCalls + ArrowCalls + MoveCalls), ab: Ptr, logic: bool) -> R<()> {
    for (flag, off) in [(0xce, 0x130), (0xd0, 0x138)] {
        if c.u8(ab, flag, "ability+0xce pending / +0xd0 held")? != 0 {
            if lv_i32(c, ab, off)? > 0 {
                return Ok(());
            }
        }
    }
    if c.u8(ab, 0xca, "ability+0xca active")? == 0 {
        return Ok(());
    }
    let data = c.ptr(ab, 0x18, "ability+0x18 data")?;
    if !data_has_property(c, data, 0x32)? {
        damage_spawn_release(c, ab, data)?;
    }
    if data_has_property(c, data, 0x35)? {
        heal_pulse(c, ab, data)?;
    }
    combat_boost(c, ab, data, logic)?;
    if data_has_property(c, data, 0x4a)? {
        percent_health_increase(c, ab, data)?;
    }
    c.dash_scan(ab)?;
    if data_has_property(c, data, 0x3d)? {
        attach_follow(c, ab)?;
    }
    Ok(())
}

pub(super) fn combat_boost(c: &mut impl Mem, ab: Ptr, data: Ptr, logic: bool) -> R<()> {
    let boosts = data_has_property(c, data, 0x2c)? || data_has_property(c, data, 0x2d)?;
    let combat = if boosts { c.ptr(ab, 0x40, "ability+0x40 combat")? } else { 0 };
    if combat != 0 {
        let (dmg, speed) = (c.i32(data, 0x84, "ability data+0x84 damage %")?, c.i32(data, 0x88, "ability data+0x88 speed %")?);
        apply_boost(c, combat, dmg, speed, if logic { 2 } else { 1 }, 2)?;
    }
    Ok(())
}

/// The max HP boost is refreshed every sub-step while the ability is active.
pub(super) fn percent_health_increase(c: &mut impl HitCalls, ab: Ptr, data: Ptr) -> R<()> {
    let hp = c.ptr(ab, 0x48, "ability+0x48 hitpoint")?;
    let permil = c.i32(data, 0xd8, "ability data+0xd8 PercentHealthIncrease")?.wrapping_mul(10);
    max_hp_boost(c, hp, &Boost { permil, min: 0, max: 0, ms: 0x41 })
}

/// Heals once each time the ability clock enters a new interval, only below max HP.
pub(super) fn heal_pulse(c: &mut impl HitCalls, ab: Ptr, data: Ptr) -> R<()> {
    let hp = c.ptr(ab, 0x48, "ability+0x48 hitpoint")?;
    if c.hp_read(hp, REVIVED, 1, "hp+0x31 revived")? != 0 || c.i32(hp, 0x98, "hp+0x98 extra life")? > 0 {
        return Ok(());
    }
    let per = c.i32(data, 0x3bc, "ability data+0x3bc heal interval")?;
    // sdiv by 0 is 0 on arm64
    let bucket = if per == 0 { 0 } else { c.i32(ab, 0xf4, "ability+0xf4 active clock")?.wrapping_div(per) };
    if bucket == c.i32(ab, 0x12c, "ability+0x12c heal bucket")? {
        return Ok(());
    }
    c.set_i32(ab, 0x12c, bucket, "ability+0x12c heal bucket")?;
    if c.i32(hp, 0x1c, "hp+0x1c max hp")? <= c.hp_i32(hp, HP, "hp+0x20 hp")? {
        return Ok(());
    }
    let heal = c.i32(data, 0x3b8, "ability data+0x3b8 heal")?;
    let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
    hit(c, hp, heal.wrapping_neg(), -1, owner)
}
