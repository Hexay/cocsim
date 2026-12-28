//! The spell's other pulse effects, each enabled by its own SpellData column.
use super::boost_aura::apply_boost;
use super::hit::{HP, hit};
use super::mem::{Ptr, R, missing};
use super::object::{combat_getter, hitpoint_getter};
use super::projectile_land::ProjCalls;
use super::spell_jump::jump;
use super::target_tests::is_wall;
use super::spell_summon::{Kind, Summon};
use super::spell_tick::{lv, radius, scalar};

/// The pulse effects; returns how many characters a Recall held this pulse (spell_recall.rs `hand_over`).
pub fn effect_gates(c: &mut impl ProjCalls, s: Ptr, team: i32, ox: i32, oy: i32) -> R<i32> {
    let mut recalled = 0;
    let r = radius(c, s)?;
    let set = |c: &mut _, off, name: &str| -> R<bool> { Ok(lv(c, s, off, name)? != 0) };
    if r >= 1 && set(c, 0x160, "SpellData+0x160 DuplicateHousing")? {
        c.summon_troops(Summon { spell: s, x: 0, y: 0, kind: Kind::Clone })?;
    }
    if r >= 1 && set(c, 0x2d0, "SpellData+0x2d0 PoisonDPS")? {
        super::poison_spell::poison(c, s)?;
    }
    if set(c, 0x148, "SpellData+0x148 SpeedBoost")? || set(c, 0x2d8, "SpellData+0x2d8 AttackSpeedBoost")?
        || set(c, 0x158, "SpellData+0x158 DamageBoostPercent")? {
        super::boost_aura::boost_aura(c, s)?;
    }
    if team == 0 && set(c, 0x190, "SpellData+0x190 JumpBoostMS")? {
        let ms = lv(c, s, 0x190, "SpellData+0x190 JumpBoostMS")?;
        let (x, y) = (c.i32(s, 0x20, "spell+0x20 x")?.wrapping_add(ox), c.i32(s, 0x24, "spell+0x24 y")?.wrapping_add(oy));
        jump(c, s, (x, y), r, ms, 0)?;
    }
    if scalar(c, s, 0x3d8, "SpellData+0x3d8 ShrinkReduceSpeedRatio")? != 0
        || scalar(c, s, 0x3dc, "SpellData+0x3dc ShrinkHitpointsRatio")? != 0 {
        let at = (c.i32(s, 0x20, "spell+0x20 x")?.wrapping_add(ox), c.i32(s, 0x24, "spell+0x24 y")?.wrapping_add(oy));
        super::spell_shrink::shrink(c, s, at)?;
    }
    if set(c, 0x1a8, "SpellData+0x1a8 BuildingDamageBoostPercent")? {
        building_boost(c, s, team, ox, oy)?;
    }
    if set(c, 0x300, "SpellData+0x300 SummonTroop")? && c.i32(s, 0x1a4, "spell+0x1a4")? != 0 {
        let (x, y) = (c.i32(s, 0x20, "spell+0x20 x")?.wrapping_add(ox), c.i32(s, 0x24, "spell+0x24 y")?.wrapping_add(oy));
        c.summon_troops(Summon { spell: s, x, y, kind: Kind::Troops })?;
    }
    if c.ptr(s, 0x1e8, "spell+0x1e8 carried")? != 0 && c.i32(s, 0x1f4, "spell+0x1f4 carried count")? > 0 {
        let (x, y) = (c.i32(s, 0x20, "spell+0x20 x")?.wrapping_add(ox), c.i32(s, 0x24, "spell+0x24 y")?.wrapping_add(oy));
        c.summon_troops(Summon { spell: s, x, y, kind: Kind::Carried })?;
    }
    if scalar(c, s, 0x280, "SpellData+0x280 SpawnObstacle")? != 0 {
        return missing("unsupported SpawnObstacle in the way");
    }
    if set(c, 0x2b8, "SpellData+0x2b8 ExtraHealthPermil")? {
        super::extra_health::extra_health(c, s, ox, oy)?;
    }
    super::spell_shield::shields(c, s, ox, oy)?;
    // Level 0 `TornadoForce1`.
    if c.spell_level_word(s, 0x358, 0, "SpellData+0x358 TornadoForce1")? >= 1 {
        let centre = (c.i32(s, 0x20, "spell+0x20 x")?.wrapping_add(ox), c.i32(s, 0x24, "spell+0x24 y")?.wrapping_add(oy));
        let ms = lv(c, s, 0x188, "SpellData+0x188 TimeBetweenHitsMS")?;
        super::tornado::tornado(c, s, centre, r, ms)?;
    }
    if r >= 1 && scalar(c, s, 0x3e9, "SpellData+0x3e9 DestroyWalls")? != 0 {
        destroy_walls(c, s, r)?;
    }
    if r >= 1 && set(c, 0x418, "SpellData+0x418 RecallHousing")? && c.i32(s, 0x148, "spell+0x148 pulses")? == 0 {
        recalled = super::spell_recall::recall(c, s)?;
    }
    if scalar(c, s, 0x48c, "SpellData+0x48c MasterAura")? != 0 {
        return missing("unsupported MasterAura");
    }
    if lv(c, s, 0x420, "SpellData+0x420 GraveyardHousing")? > 0 && scalar(c, s, 0x438, "SpellData+0x438 GraveyardUnitHousing")? > 0 {
        return missing("unsupported graveyard");
    }
    Ok(recalled)
}

/// Buildings whose centre is strictly within `r` of (sx, sy).
pub(super) fn gather(c: &mut impl ProjCalls, sx: i32, sy: i32, r: i32) -> R<Vec<Ptr>> {
    if r > 0x2800 {
        return missing("unsupported wide gather");
    }
    super::grid::buildings(c, (sx, sy), r, false)
}

/// Boosts the damage of every live, armed building of the spell's side (flipped by `BoostDefenders`) within reach.
fn building_boost(c: &mut impl ProjCalls, s: Ptr, team: i32, ox: i32, oy: i32) -> R<()> {
    let side = if scalar(c, s, 0x408, "SpellData+0x408 BoostDefenders")? != 0 { (team != 1) as i32 } else { team };
    let pct = lv(c, s, 0x1a8, "SpellData+0x1a8 BuildingDamageBoostPercent")?;
    let ticks = lv(c, s, 0x140, "SpellData+0x140 BoostTimeMS")?.wrapping_mul(60) / 1000 / 4;
    let (sx, sy) = (c.i32(s, 0x20, "spell+0x20 x")?.wrapping_add(ox), c.i32(s, 0x24, "spell+0x24 y")?.wrapping_add(oy));
    let r = radius(c, s)?.wrapping_add(1);
    for o in gather(c, sx, sy, r)? {
        let (hp, combat) = (hitpoint_getter(c, o)?, combat_getter(c, o)?);
        if hp == 0 || combat == 0 || c.i32(hp, 0x14, "hp+0x14 team")? != side || c.hp_i32(hp, HP, "hp+0x20 hp")? < 1
            || c.u8(combat, 0x27e, "combat+0x27e active")? == 0 {
            continue;
        }
        apply_boost(c, combat, pct, 0, ticks, 0)?;
    }
    Ok(())
}

/// `DestroyWalls`: every standing enemy wall within the radius takes its full HP as damage, ignoring spell immunity.
/// The strike offset does not apply.
fn destroy_walls(c: &mut impl ProjCalls, s: Ptr, r: i32) -> R<()> {
    let (sx, sy) = (c.i32(s, 0x20, "spell+0x20 x")?, c.i32(s, 0x24, "spell+0x24 y")?);
    let team = c.i32(s, 0x150, "spell+0x150 team")?;
    for o in gather(c, sx, sy, r)? {
        if !is_wall(c, o)? {
            continue;
        }
        let hp = hitpoint_getter(c, o)?;
        if hp == 0 || c.i32(hp, 0x14, "hp+0x14 team")? == team {
            continue;
        }
        let full = c.hp_i32(hp, HP, "hp+0x20 hp")?;
        if full != 0 {
            hit(c, hp, full, 0, s)?;
        }
    }
    Ok(())
}
