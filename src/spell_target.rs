//! Targeted spells such as Revive: the first update picks a target and throws a projectile at it, and the pulse raises
//! a dead hero.
use super::grid::{buildings, characters};
use super::ability_arrow::ArrowCalls;
use super::area_hit::targetable;
use super::fire_aim::Projectile;
use super::hit::{HP, HitCalls};
use super::mem::{Mem, Ptr, R, missing};
use super::mover::MoveCalls;
use super::object::{combat_getter, hitpoint_getter, hp_0_test, movement_getter};
use super::override_end::override_end;
use super::projectile_land::ProjCalls;
use super::shot::pdata;
use super::shot_object::{PData, Proj, aim_track, construct, launch};
use super::spell_tick::{lv, scalar};
use super::target_tests::{disabled, is_hero};
use super::trap_tick::snap_passable;
use super::vt::{box_point, x, y};

/// Picks the nearest candidate within `TargetingRadius`. Candidates are dead ones for a resurrect spell and living ones
/// otherwise, and `BoostDefenders` picks the defending side.
pub fn first_update(c: &mut impl ProjCalls, s: Ptr) -> R<()> {
    let r = scalar(c, s, 0x488, "SpellData+0x488 TargetingRadius")?;
    let defenders = scalar(c, s, 0x408, "SpellData+0x408 BoostDefenders")? != 0;
    let revive = lv(c, s, 0x490, "SpellData+0x490 ResurrectHitpointPercentage")? > 0;
    if revive && c.i32(s, 0x1e0, "spell+0x1e0 preset target")? != -1 {
        return missing("unsupported preset target +0x1e0");
    }
    let at = (c.i32(s, 0x20, "spell+0x20 x")?, c.i32(s, 0x24, "spell+0x24 y")?);
    let skip_team = defenders as i32 ^ 1;
    let (mut best, mut pick) = (r.wrapping_mul(r), 0);
    let mut near = if defenders { buildings(c, at, r, true)? } else { Vec::new() };
    near.extend(characters(c, at, r)?);
    for o in near {
        if !is_hero(c, o)? && c.get_type(o)? != 0 || !targetable(c, o)? || revive == hp_0_test(c, o)? {
            continue;
        }
        let hp = hitpoint_getter(c, o)?;
        if hp == 0 || c.i32(hp, 0x14, "hp+0x14 team")? == skip_team {
            continue;
        }
        let combat = combat_getter(c, o)?;
        if combat == 0 || c.i32(combat, 0x278, "combat+0x278")? > 0 || c.ptr(combat, 0x4a0, "combat+0x4a0")? != 0 {
            continue;
        }
        if c.get_type(o)? == 0 && disabled(c, o)? {
            continue;
        }
        let (bx, by) = box_point(c, at.0, at.1, o)?;
        let (dx, dy) = (bx.wrapping_sub(at.0), by.wrapping_sub(at.1));
        let d2 = dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy));
        if d2 < best {
            (best, pick) = (d2, o);
        }
    }
    if pick == 0 {
        return Ok(());
    }
    // pick +0x10 vt+0x1c0 is presentation
    c.write(s + 0x1d8, 8, pick, "spell+0x1d8 target")?;
    if scalar(c, s, 0x210, "SpellData+0x210 TargetedProjectile")? != 0 {
        c.targeted_projectile(s, pick)?;
    }
    Ok(())
}

pub fn projectile(c: &mut (impl ArrowCalls + ProjCalls), s: Ptr, t: Ptr) -> R<()> {
    // data +0x210 is served as the ProjectileData's GlobalID (overlay_data.py)
    let gid = scalar(c, s, 0x210, "SpellData+0x210 TargetedProjectile")? as u32;
    let pd = pdata(c, &Projectile { tracks: true, spread: 0, pull: false, gid, drawn: (0, 0) })?;
    let mut pr = construct(c, &pd, s)?;
    hit_overrides(c, s, &mut pr)?;
    let (sx, sy) = (c.i32(s, 0x20, "spell+0x20 x")?, c.i32(s, 0x24, "spell+0x24 y")?);
    launch(c, &mut pr, &pd, s, sx, sy)?;
    let aim = PData { random_hit: false, ..pd };
    let to = (x(c, t)?, y(c, t)?);
    aim_track(c, &mut pr, &aim, to, 0, t)?;
    c.add_projectile(pr);
    Ok(())
}

/// The HitSpell and level a spell passes on to its projectiles.
pub(super) fn hit_overrides(c: &mut impl ProjCalls, s: Ptr, pr: &mut Proj) -> R<()> {
    let hit = c.ptr(s, 0x1f8, "spell+0x1f8 HitSpell override")?;
    if hit != 0 {
        pr.set_ptr(0x1a0, hit);
    }
    // Only a projectile's HitSpell cast sets this, so an unreadable byte counts as 0.
    if c.u8(s, 0x204, "spell+0x204 HitSpell level set").unwrap_or(0) != 0 {
        pr.set_i32(0x1a8, c.i32(s, 0x200, "spell+0x200 HitSpell level")?);
    }
    Ok(())
}

pub fn revive(c: &mut impl ProjCalls, s: Ptr) -> R<()> {
    let pct = lv(c, s, 0x490, "SpellData+0x490 ResurrectHitpointPercentage")?;
    let t = c.ptr(s, 0x1d8, "spell+0x1d8 target")?;
    if pct < 1 || t == 0 || c.get_type(t)? != 1 {
        return Ok(());
    }
    c.revive(t, pct)
}

/// Raises a dead hero on an open spot nearby (or in place if it flies) with `pct` / 10000 of its HP, and resets its
/// movement and combat state.
pub fn rise(c: &mut (impl MoveCalls + HitCalls), hero: Ptr, pct: i32) -> R<()> {
    if hp_0_test(c, hero)? {
        return Ok(());
    }
    let (hx, hy) = (c.i32(hero, 0x20, "char+0x20 x")?, c.i32(hero, 0x24, "char+0x24 y")?);
    let r = c.global_i32(0x658)?;
    let (px, py) = match snap_passable(c, hx, hy, r)? {
        Some(p) => p,
        None if c.u8(hero, 0x190, "char+0x190 flies")? != 0 => (hx, hy),
        None => return Ok(()),
    };
    c.set_i32(hero, 0x20, px, "char+0x20 x")?;
    c.set_i32(hero, 0x24, py, "char+0x24 y")?;
    let mov = movement_getter(c, hero)?;
    if mov != 0 {
        c.set_i32(mov, 0x70, px, "mov+0x70 x")?;
        c.set_i32(mov, 0x74, py, "mov+0x74 y")?;
        c.set_i32(mov, 0x5c, 0, "mov+0x5c")?;
        c.write(mov + 0x64, 2, 0, "mov+0x64")?;
        c.write(mov + 0x69, 1, 0, "mov+0x69")?;
    }
    let cap = c.global_i32(0x700)?;
    let hp = hitpoint_getter(c, hero)?;
    let set = rise_hp(c, hp, pct, cap)?;
    c.set_hp_i32(hp, HP, set, "hp+0x20 hp")?;
    c.write(hero + 0x220, 1, 0, "char+0x220")?;
    let combat = combat_getter(c, hero)?;
    override_end(c, combat, 0, 1)?;
    c.write(hero + 0x1a4, 1, 0, "char+0x1a4")?;
    c.set_i32(hero, 0x130, 0, "char+0x130")
}

/// Sets and returns the revived HP: max · pct / 10000, limited to `cap` when `cap` is at least 1.
pub fn rise_hp(c: &mut impl Mem, hp: Ptr, pct: i32, cap: i32) -> R<i32> {
    let max = c.i32(hp, 0x1c, "hp+0x1c max")?;
    let v = max.wrapping_mul(pct) / 10000;
    let v = if v <= cap || cap < 1 { v } else { cap };
    let set = if v < 1 { 0 } else { v.wrapping_mul(100).min(max) };
    c.set_i32(hp, 0x5c, 0, "hp+0x5c")?;
    c.set_i32(hp, 0x64, 0, "hp+0x64")?;
    Ok(set)
}
