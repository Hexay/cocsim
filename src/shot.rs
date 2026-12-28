//! Creates one shot of an attack: its damage, bounces, slow and aim.
use super::bounce_queue::{bounce_list, bounces, points, queue};
use super::ability::{ability_active_with_property, damage_radius, fixed_targeting, hero_percent_override, immunity_check, min_range_override, slow_overrides};
use super::damage2::attack_layer;
use super::fire_aim::{Projectile, facing, reach};
use super::hit::{HitCalls, heal_blocked};
use super::mem::{Ptr, R, missing};
use super::object::{combat_getter, hitpoint_getter, modifier_lookup};
use super::range::level_index;
use super::shot_object::{PData, Proj, aim_at, aim_track, construct, launch};
use super::strike::shot_damage;
use super::target_tests::preferred_target;
use super::vt::{flies, x, y};

pub trait ShotCalls: HitCalls {
    /// ProjectileData word `off` (level 0) by GlobalID.
    fn pdata(&mut self, gid: u32, off: u64, what: &str) -> R<i32>;
    /// Address of the projectile data for `gid`.
    fn pdata_ptr(&mut self, gid: u32) -> Ptr;
    /// Bunker `bk`'s slot list (+0x18, a driver record) and its replacement (cc_share.rs).
    fn bunker_slots(&mut self, bk: Ptr) -> R<Vec<super::bunker::Slot>>;
    fn set_bunker_slots(&mut self, bk: Ptr, slots: Vec<super::bunker::Slot>) -> R<()>;
}

fn overridden(c: &mut impl ShotCalls, mods: Ptr, prop: i32, what: &str) -> R<()> {
    if mods != 0 && immunity_check(c, mods, prop)? {
        return missing(format!("unsupported {what} override (property={prop:#x})"));
    }
    Ok(())
}

pub(super) fn pdata(c: &mut impl ShotCalls, p: &Projectile) -> R<PData> {
    let g = p.gid;
    if c.pdata(g, 0x93, "ProjectileData+0x93 SnapTargetToPassable")? != 0 {
        return missing("unsupported snap to passable");
    }
    // +0xa0 is served as the HitSpell's GlobalID (overlay_data.py)
    let spell = c.pdata(g, 0xa0, "ProjectileData+0xa0 HitSpell")? as u32;
    Ok(PData {
        def: c.pdata_ptr(g),
        hit_spell: if spell != 0 { c.pdata_ptr(spell) } else { 0 },
        hit_level: c.pdata(g, 0xa8, "ProjectileData+0xa8 HitSpellLevel")?,
        start_offset: c.pdata(g, 0x8c, "ProjectileData+0x8c StartOffset")?,
        random_hit: c.pdata(g, 0x90, "ProjectileData+0x90 RandomHitPositionOnCharacters")? != 0,
        small_hit: c.pdata(g, 0x91, "ProjectileData+0x91 SmallRandomHitPositionOnBuildings")? != 0,
        returning: c.pdata(g, 0xd8, "ProjectileData+0xd8 ReturningProjectile")? != 0,
        both_layers: c.pdata(g, 0xe5, "ProjectileData+0xe5 HitsGroundAndAir")? != 0,
        pull: p.pull,
    })
}

/// The class that takes a damage multiplier, and the percent. The preferred target's applies when it is not 100.
fn class_pair(c: &mut impl ShotCalls, combat: Ptr, mods: Ptr) -> R<(Ptr, i32)> {
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let (pt, ppct) = (c.ptr(combat, 0x230, "combat+0x230 PreferredTarget")?, c.i32(combat, 0x238, "combat+0x238 percent")?);
    if pt != 0 && ppct != 100 {
        return Ok((pt, ppct));
    }
    overridden(c, mods, 0x2e, "no ExtraDamageTarget word")?;
    let dt = c.ptr(data, 0x228, "data+0x228 DamageMultiplierTarget")?;
    let dp = c.i32(data, 0x230, "data+0x230 DamageMultiplierPercent")?;
    Ok(if dt == 0 { (0, 100) } else { (if dp != 100 { dt } else { 0 }, dp) })
}

/// Aims one shot.
fn aim(c: &mut impl ShotCalls, pr: &mut Proj, pd: &PData, combat: Ptr, t: Ptr, p: &Projectile, team: i32, flyer: bool)
       -> R<()> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let mods = modifier_lookup(c, owner)?;
    let centre = |c: &mut _, o| -> R<(i32, i32)> { Ok((x(c, o)?, y(c, o)?)) };
    if t == 0 && (c.i32(combat, 0x38c, "combat+0x38c group count")? >= 1 || c.i32(combat, 0x168, "combat+0x168 burst")? >= 1) {
        let at = (c.i32(combat, 0x330, "combat+0x330 group point")?, c.i32(combat, 0x334, "combat+0x334")?);
        return aim_at(c, pr, pd, at, team, flyer);
    }
    let self_aoe = c.u8(data, 0xdb, "data+0xdb SelfAsAoeCenter")? != 0;
    if self_aoe && c.u8(data, 0xdf, "data+0xdf CanAttackWhileMoving")? != 0 {
        let at = centre(c, owner)?;
        return aim_at(c, pr, pd, at, team, flyer);
    }
    if t == 0 && !(mods != 0 && fixed_targeting(c, mods)?) {
        return Ok(());
    }
    let wave = c.i32(data, 0x128, "data+0x128 ShockwavePushStrength")?;
    let pen_ability = mods != 0 && immunity_check(c, mods, 0x30)?;
    if wave != 0 {
        return wave_init(c, pr, combat, t, team, flyer, pen_ability);
    }
    if pen_ability || c.u8(data, 0xdc, "data+0xdc PenetratingProjectile")? != 0 {
        return penetrating(c, pr, pd, combat, t, p, team, flyer, pen_ability);
    }
    if self_aoe {
        let at = centre(c, owner)?;
        return aim_at(c, pr, pd, at, team, flyer);
    }
    if t == 0 {
        return missing("fire: projectile aim of a null target");
    }
    if p.tracks {
        let (s, salt) = (centre(c, owner)?, c.i32(combat, 0x110, "combat+0x110 shots")?);
        return aim_track(c, pr, pd, s, salt, t);
    }
    if p.spread != 0 {
        let at = centre(c, t)?;
        return aim_at(c, pr, pd, (at.0.wrapping_add(p.drawn.0), at.1.wrapping_add(p.drawn.1)), team, flyer);
    }
    let mut at = centre(c, t)?;
    if c.get_type(t)? == 0 {
        // the ground point stored when the combat aimed
        at.0 = at.0.wrapping_add(c.i32(combat, 0xa8, "combat+0xa8 aim x")?);
        at.1 = at.1.wrapping_add(c.i32(combat, 0xac, "combat+0xac aim y")?);
    }
    aim_at(c, pr, pd, at, team, flyer)
}

/// A wave aims along the combat's aim point and sweeps an expanding arc.
fn wave_init(c: &mut impl ShotCalls, pr: &mut Proj, combat: Ptr, t: Ptr, team: i32, flyer: bool, pen: bool) -> R<()> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let mods = modifier_lookup(c, owner)?;
    let r = reach(c, combat, pen)?;
    let mut layer = !flyer as i32;
    let tc = if t != 0 { combat_getter(c, t)? } else { 0 };
    let td = if tc != 0 { c.ptr(tc, 0x18, "combat+0x18 data")? } else { 0 };
    if td != 0 && c.u8(td, 0xd5, "data+0xd5")? != 0 {
        let level = c.ptr(owner, 8, "obj+0x8 level")?;
        let mode = level_index(c, level)?;
        layer = attack_layer(c, combat, mode)?;
    }
    let s = (x(c, owner)?, y(c, owner)?);
    let aim = (s.0.wrapping_add(c.i32(combat, 0xa8, "combat+0xa8 aim x")?),
               s.1.wrapping_add(c.i32(combat, 0xac, "combat+0xac aim y")?));
    let min = if mods != 0 && immunity_check(c, mods, 1)? {
        min_range_override(c, mods)?
    } else {
        c.i32(data, 0x30, "data+0x30 MinAttackRange")?
    };
    pr.set_i32(0x1e8, layer);
    pr.set_pair(0x170, (aim.0 << 3, aim.1 << 3));
    pr.set_i32(0x1c8, team);
    pr.set_i32(0x210, facing(c, owner)?);
    pr.set_i32(0x214, c.i32(data, 0x12c, "data+0x12c wave arc")?);
    pr.set_pair(0x224, s);
    pr.set_i32(0x218, c.i32(data, 0x130, "data+0x130 wave expand")?);
    pr.set_i32(0x21c, min);
    pr.set_i32(0x220, r.wrapping_add(0x100));
    pr.set_i32(0x20c, c.i32(data, 0x128, "data+0x128 ShockwavePushStrength")?);
    Ok(())
}

/// A penetrating shot aims at a point or tracks the target, and gets a hit radius and extra range.
fn penetrating(c: &mut impl ShotCalls, pr: &mut Proj, pd: &PData, combat: Ptr, t: Ptr, p: &Projectile, team: i32,
               flyer: bool, pen_ability: bool) -> R<()> {
    if pen_ability {
        return missing("unsupported penetrating overrides (property=0x30)");
    }
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let s = (x(c, owner)?, y(c, owner)?);
    if p.tracks {
        if t == 0 {
            return missing("fire: penetrating tracking shot of a null target");
        }
        let salt = c.i32(combat, 0x110, "combat+0x110 shots")?;
        aim_track(c, pr, pd, s, salt, t)?;
    } else {
        let at = (s.0.wrapping_add(c.i32(combat, 0xa8, "combat+0xa8 aim x")?),
                  s.1.wrapping_add(c.i32(combat, 0xac, "combat+0xac aim y")?));
        aim_at(c, pr, pd, at, team, flyer)?;
    }
    pr.set_i32(0x238, c.i32(data, 0x1c4, "data+0x1c4 PenetratingRadius")?);
    pr.set_u8(0x281, 1);
    pr.set_i32(0x23c, c.i32(data, 0x1c8, "data+0x1c8 PenetratingExtraRange")?);
    Ok(())
}

/// An active ability can override the spell the shot casts on hit, and its level.
pub(super) fn ability_hit_spell(c: &mut impl ShotCalls, mods: Ptr, pr: &mut Proj) -> R<()> {
    if mods == 0 {
        return Ok(());
    }
    for (prop, off) in [(0x6f, 0xc8), (0x70, 0xd0)] {
        for a in c.ptr_list(mods, 0x18, 0x24, "abilities+0x18 list")? {
            if ability_active_with_property(c, a, prop)? {
                let data = c.ptr(a, 0x18, "ability+0x18 data")?;
                if prop == 0x6f {
                    pr.set_ptr(0x1a0, c.ptr(data, off, "ability data+0xc8 HitSpellOverride")?);
                } else {
                    pr.set_i32(0x1a8, c.i32(data, off, "ability data+0xd0 HitSpellLevelOverride")?);
                }
                break;
            }
        }
    }
    Ok(())
}

/// Shot `k` of `n` with projectile `p` at target `t`.
pub fn shot(c: &mut impl ShotCalls, combat: Ptr, t: Ptr, p: Projectile, k: i32, n: i32) -> R<Proj> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let mods = modifier_lookup(c, owner)?;
    if p.gid == 0 {
        return missing("projectile GlobalID not served");
    }
    let flyer = t != 0 && flies(c, t)?;
    let dmg = shot_damage(c, combat, owner, t)?;
    let bounce = bounces(c, combat, owner, mods)?;
    let (class, class_pct) = class_pair(c, combat, mods)?;
    let pd = pdata(c, &p)?;
    let mut pr = construct(c, &pd, owner)?;
    ability_hit_spell(c, mods, &mut pr)?;
    pr.set_i32(0x2a8, c.i32(combat, 0x110, "combat+0x110 shots")?);
    if c.get_type(owner)? == 1 && c.pdata(p.gid, 0xe4, "ProjectileData+0xe4 HasBunkerTroops")? != 0
        && let Some((unit, level)) = super::cc_share::carried(c, owner)? {
        pr.set_ptr(0x2b0, unit);
        pr.set_i32(0x2b8, level);
    }
    let s = (x(c, owner)?, y(c, owner)?);
    launch(c, &mut pr, &pd, owner, s.0, s.1)?;
    bounce_list(&mut pr, bounce);
    if n.wrapping_sub(c.i32(data, 0x1dc, "data+0x1dc DummyProjectileCount")?) <= k {
        pr.set_u8(0x283, 1);
    }
    let ohp = hitpoint_getter(c, owner)?;
    let team = if ohp == 0 { -1 } else { c.i32(ohp, 0x14, "hp+0x14 team")? };
    aim(c, &mut pr, &pd, combat, t, &p, team, flyer)?;
    launch(c, &mut pr, &pd, owner, s.0, s.1)?;
    let thp = if t != 0 { hitpoint_getter(c, t)? } else { 0 };
    let dmg = if thp != 0 && dmg < 0 && heal_blocked(c, thp)? { 0 } else { dmg };
    pr.set_i32(0x198, dmg);
    pr.set_i32(0x2a0, super::mini_level::spell_boost(c, owner)?);
    pr.set_ptr(0x1d0, preferred_target(c, combat)?);
    pr.set_ptr(0x1d8, class);
    pr.set_i32(0x1e0, class_pct);
    let boost = c.i32(combat, 0x250, "combat+0x250 boost")?.max(c.i32(combat, 0x254, "combat+0x254 boost")?)
        .max(c.i32(combat, 0x258, "combat+0x258 boost")?).max(0);
    let weaken = if c.i32(combat, 0x25c, "combat+0x25c weaken timer")? >= 1 { c.i32(combat, 0x260, "combat+0x260 weaken")? } else { 0 };
    pr.set_i32(0x29c, weaken.wrapping_add(c.i32(combat, 0x470, "combat+0x470")?).wrapping_add(boost));
    let hero_pct = if mods != 0 && immunity_check(c, mods, 0x6e)? {
        hero_percent_override(c, mods)?
    } else {
        c.i32(data, 0x240, "data+0x240 hero percent")?
    };
    pr.set_i32(0x288, hero_pct);
    pr.set_i32(0x1c4, damage_radius(c, mods, data)?);
    for (off, what) in [(0xe0, "data+0xe0 pushback"), (0xe4, "data+0xe4"), (0xe8, "data+0xe8")] {
        pr.set_i32(0x1ec + (off - 0xe0) as usize, c.i32(data, off, what)?);
    }
    let (mut slow, mut pct) = (c.i32(data, 0x234, "data+0x234 slow time")?, c.i32(data, 0x238, "data+0x238 slow")?);
    if mods != 0 && immunity_check(c, mods, 0xc)? {
        (slow, pct) = slow_overrides(c, mods)?;
    }
    if slow > 0 {
        pr.set_i32(0x1f8, slow / 64);
        pr.set_i32(0x1fc, pct);
    }
    overridden(c, mods, 0x3f, "no freeze word")?;
    pr.set_i32(0x200, c.i32(data, 0x11c, "data+0x11c wave slow")?);
    pr.set_i32(0x204, c.i32(data, 0x120, "data+0x120 wave slow time")?);
    pr.set_i32(0x1c8, team);
    let pts = points(c, combat, t)?;
    queue(&mut pr, &pts);
    Ok(pr)
}
