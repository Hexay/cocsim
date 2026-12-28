//! Poison on hit abilities: poisons the character hit and applies the spell's slow for a time.
use super::ability::ability_active_with_property;
use super::boost_aura::{Boost, level_boost};
use super::hit_spell::HitSpellCalls;
use super::mem::{Ptr, R};
use super::object::{hitpoint_getter, hp_0_test};
use super::poison_spell::poison_apply;
use super::projectile_land::ProjCalls;
use super::target_class::target_class;
use super::target_tests::is_hero;

pub fn ability_on_hit(c: &mut impl ProjCalls, mods: Ptr, t: Ptr) -> R<()> {
    if t == 0 || c.get_type(t)? != 1 || !hp_0_test(c, t)? {
        return Ok(());
    }
    for ab in c.ptr_list(mods, 0x18, 0x24, "abilities+0x18 list")? {
        if ability_active_with_property(c, ab, 0x4f)? {
            hit_poison(c, ab, t)?;
        }
    }
    Ok(())
}

/// The caller has already checked the target and the ability.
fn hit_poison(c: &mut impl ProjCalls, ab: Ptr, t: Ptr) -> R<()> {
    let data = c.ptr(ab, 0x18, "ability+0x18 data")?;
    let spell = c.poison_spell_gid(ab)?;
    if spell == 0 {
        return Ok(());
    }
    let lvl = c.i32(data, 0xb0, "ability data+0xb0 PoisonOnHitSpellLevel")?;
    let ms = c.i32(data, 0xb4, "ability data+0xb4 PoisonOnHitDuration")?;
    // Targets immune to the spell are skipped.
    if target_class(c, t)? & word(c, spell, 0x40c, 0, "SpellData+0x40c immunity mask")? as u32 != 0 {
        return Ok(());
    }
    let mut dps = word(c, spell, 0x2d0, lvl, "SpellData+0x2d0 PoisonDPS")?;
    if dps != 0 {
        let ramp = word(c, spell, 0x2e0, 0, "SpellData+0x2e0 PoisonIncreaseSlowly")? != 0;
        if is_hero(c, t)? {
            dps = word(c, spell, 0x2ac, 0, "SpellData+0x2ac HeroDamageMultiplier")?.wrapping_mul(dps) / 100;
        }
        let hp = hitpoint_getter(c, t)?;
        poison_apply(c, hp, dps, ramp)?;
    }
    let speed = word(c, spell, 0x148, lvl, "SpellData+0x148 SpeedBoost")?;
    let attack_speed = word(c, spell, 0x2d8, lvl, "SpellData+0x2d8 AttackSpeedBoost")?;
    if speed == 0 && attack_speed == 0 {
        return Ok(());
    }
    let b = Boost {
        speed, speed2: word(c, spell, 0x150, lvl, "SpellData+0x150 SpeedBoost2")?,
        damage: word(c, spell, 0x158, lvl, "SpellData+0x158 DamageBoostPercent")?, attack_speed, ticks: ms / 16,
        linked: true, mov_slot: 3, slot: -1,
    };
    level_boost(c, t, &b)
}

/// SpellData per-level column `off`, element `lvl` (scalars at level 0), by the spell's GlobalID.
fn word(c: &mut impl HitSpellCalls, spell: u32, off: u64, lvl: i32, what: &str) -> R<i32> {
    c.spell_column(spell, off, lvl, what)
}
