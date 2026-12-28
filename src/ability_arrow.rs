//! Projectiles an ability fires when it activates: how they spread, pick targets, bounce and penetrate.
use super::ability::{data_has_property, immunity_check};
use super::ability_deactivate::deactivate;
use super::ability_projectile::AbilityCalls;
use super::check_spawning::angle;
use super::fire_aim::{facing, rotate, set_length};
use super::hit_spell::HitSpellCalls;
use super::mem::{Ptr, R, missing};
use super::object::modifier_lookup;
use super::ricochet::{Bounce, BounceCalls, apply, pick};
use super::shot::{ShotCalls, pdata};
use super::bounce_queue::bounce_list;
use super::shot_object::{PData, Proj, aim_at, construct, launch};
use super::vt::{x, y};

pub trait ArrowCalls: ShotCalls + AbilityCalls + BounceCalls + HitSpellCalls {
    fn add_projectile(&mut self, p: Proj);
    /// The level clock as seen during the current frame. It advances when the frame ends.
    fn level_clock(&mut self, level: Ptr) -> R<i32>;
    /// The ability's preferred target building class.
    fn ability_pref_class(&mut self, ab: Ptr) -> R<Ptr>;
    fn extra_abilities(&mut self, ab: Ptr, mods: Ptr) -> R<()>;
    /// Releases the ability's troops. Does nothing unless the simulator is building them itself.
    fn release_troops(&mut self, ab: Ptr, n: i32) -> R<()>;
    fn dash_scan(&mut self, ab: Ptr) -> R<()>;
    fn dash(&mut self, ab: Ptr) -> R<()>;
    /// Returns 0 when there is no target.
    fn cast_spell_target(&mut self, ab: Ptr) -> R<Ptr>;
    fn health_override(&mut self, hp: Ptr) -> R<()>;
    fn snap_passable(&mut self, x: i32, y: i32, r: i32) -> R<Option<(i32, i32)>>;
}

pub fn activation_projectiles(c: &mut impl ArrowCalls, ab: Ptr) -> R<()> {
    let d = c.ptr(ab, 0x18, "ability+0x18 data")?;
    let has = |c: &mut _, p| data_has_property(c, d, p);
    if !has(c, 0x2a)? {
        return Ok(());
    }
    let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
    let range = c.i32(d, 0x200, "ability data+0x200")?.wrapping_add(c.i32(d, 0x10, "ability data+0x10")?);
    let off = if c.i32(d, 0x228, "ability data+0x228 circle-out")? == 0 {
        let a = facing(c, owner)?.wrapping_add(c.i32(d, 0x220, "ability data+0x220 direction")?);
        rotate((range, 0), a)
    } else {
        (0, 0)
    };
    let team = team(c, ab, d)?;
    let Some(p) = c.ability_on_activation(ab)? else {
        return missing("ability: null ProjectileOnActivation");
    };
    let pd = pdata(c, &p)?;
    let n = c.i32(d, 0x22c, "ability data+0x22c count")?;
    let s = (x(c, owner)?, y(c, owner)?);
    // the DifferentTargets list: earlier projectiles' targets, excluded from later ricochet picks
    let mut taken = Vec::new();
    for i in 0..n {
        let mut pr = construct(c, &pd, owner)?;
        hit_spell(c, owner)?;
        launch(c, &mut pr, &pd, owner, s.0, s.1)?;
        if has(c, 0x30)? {
            pr.set_i32(0x238, c.i32(d, 0x204, "ability data+0x204 pierce radius")?);
            pr.set_u8(0x281, 1);
            pr.set_i32(0x23c, c.i32(d, 0x200, "ability data+0x200 extra range")?);
        }
        let bounces = c.i32(d, 0x180, "ability data+0x180 bounces")?;
        if has(c, 0x14)? {
            bounce_list(&mut pr, bounces);
        }
        let dmg = c.i32(d, 0x20, "ability data+0x20 damage")?;
        let dmg = if dmg < 1 { c.i32(d, 0x1c, "ability data+0x1c damage")? } else { dmg };
        pr.set_i32(0x198, dmg);
        pr.set_i32(0x1c4, c.i32(d, 0x24, "ability data+0x24 damage radius")?);
        pr.set_u8(0x284, 0);
        launch(c, &mut pr, &pd, owner, s.0, s.1)?;
        pr.set_i32(0x1c8, team);
        setters(c, &mut pr, ab, d)?;
        let ahead = (s.0.wrapping_add(off.0), s.1.wrapping_add(off.1));
        if c.u8(d, 0x224, "ability data+0x224 CopyTarget")? == 0 {
            free_aim(c, &mut pr, &pd, (d, owner, p.gid), ahead, (i, n), &taken)?;
        } else if bounces > 0 {
            ricochet(c, &mut pr, &pd, p.gid, false, &taken)?;
            bounce_list(&mut pr, bounces);
        } else {
            let combat = c.ptr(ab, 0x40, "ability+0x40 combat")?;
            if combat != 0 {
                let t = c.ptr(combat, 0x28, "combat+0x28 target")?;
                let at = if t == 0 {
                    ahead
                } else {
                    let v = set_length((x(c, t)?.wrapping_sub(s.0), y(c, t)?.wrapping_sub(s.1)), range);
                    (s.0.wrapping_add(v.0), s.1.wrapping_add(v.1))
                };
                aim_at(c, &mut pr, &pd, at, team, false)?;
            }
        }
        if has(c, 0x3a)? {
            return missing("unsupported ProjectileOnActivation (property=0x3a)");
        }
        let target = pr.ptr(0x168);
        c.add_projectile(pr);
        if c.u8(d, 0x230, "ability data+0x230 DifferentTargets")? != 0 && target != 0 {
            taken.push(target);
        }
    }
    if c.u8(ab, 0x148, "ability+0x148 flags")? >> 5 & 1 != 0 {
        deactivate(c, ab)?;
    }
    Ok(())
}

/// Picks a bounce target for a projectile still being built. Returns true when it found one.
fn ricochet(c: &mut impl ArrowCalls, pr: &mut Proj, pd: &PData, gid: u32, unbounded: bool, taken: &[Ptr]) -> R<bool> {
    let shooter = pr.ptr(0x158);
    if shooter == 0 {
        return Ok(false);
    }
    let range2 = if unbounded { i32::MAX } else { c.pdata(gid, 0xc8, "ProjectileData+0xc8 MaxBounceDistance²")? };
    let b = Bounce {
        at: pr.pair(0x20), shooter, target: pr.ptr(0x168), dmg: pr.i32(0x198), team: pr.i32(0x1c8),
        layer: pr.i32(0x1e8), pref: pr.ptr(0x1d0), pref2: pr.ptr(0x2c0),
        bounced: (pr.ptr(0x258) != 0).then_some(&[][..]), range2,
    };
    let got = pick(c, &b, taken)?;
    if got.target == 0 {
        return Ok(false);
    }
    apply(c, pr, pd, &got, b.at, shooter)?;
    Ok(true)
}

/// Aim without a copied target: circle outward, ricochet without a range limit, or fly straight ahead to the nearest
/// passable spot.
fn free_aim(c: &mut impl ArrowCalls, pr: &mut Proj, pd: &PData, (d, owner, gid): (Ptr, Ptr, u32), ahead: (i32, i32),
            (i, n): (i32, i32), taken: &[Ptr]) -> R<()> {
    let team = pr.i32(0x1c8);
    let r = c.i32(d, 0x228, "ability data+0x228 circle-out")?;
    let at = if r >= 1 {
        let a = angle(i, n, c.i32(owner, 0x30, "obj+0x30 id")?);
        let v = rotate((r, 0), a);
        (ahead.0.wrapping_add(v.0), ahead.1.wrapping_add(v.1))
    } else if data_has_property(c, d, 0x12)? {
        if !ricochet(c, pr, pd, gid, true, taken)? {
            let at = (x(c, owner)?.wrapping_add(0x80), y(c, owner)?.wrapping_add(0x80));
            aim_at(c, pr, pd, at, team, false)?;
        }
        bounce_list(pr, c.i32(d, 0x180, "ability data+0x180 bounces")?);
        return Ok(());
    } else {
        c.snap_passable(ahead.0, ahead.1, 0x600)?.unwrap_or(ahead)
    };
    aim_at(c, pr, pd, at, team, false)
}

/// The owner hitpoint's team (+0x48 → +0x14), flipped with data +0x3e4; -1 without one.
fn team(c: &mut impl ArrowCalls, ab: Ptr, d: Ptr) -> R<i32> {
    let hp = c.ptr(ab, 0x48, "ability+0x48 hitpoint")?;
    if hp == 0 {
        return Ok(-1);
    }
    let t = c.i32(hp, 0x14, "hp+0x14 team")?;
    Ok(if t >= 0 && c.u8(d, 0x3e4, "ability data+0x3e4")? != 0 { 1 - t } else { t })
}

fn hit_spell(c: &mut impl ArrowCalls, owner: Ptr) -> R<()> {
    let mods = modifier_lookup(c, owner)?;
    if mods != 0 && (immunity_check(c, mods, 0x6f)? || immunity_check(c, mods, 0x70)?) {
        return missing("unsupported ability HitSpell (properties 0x6f / 0x70)");
    }
    Ok(())
}

/// Applies the push, ricochet class and slow properties. Hit effects are cosmetic and stay 0.
fn setters(c: &mut impl ArrowCalls, pr: &mut Proj, ab: Ptr, d: Ptr) -> R<()> {
    if data_has_property(c, d, 7)? {
        pr.set_i32(0x1ec, c.i32(d, 0x50, "ability data+0x50 push")?);
        pr.set_i32(0x1f0, 0);
        pr.set_i32(0x1f4, 0);
    }
    if data_has_property(c, d, 0x12)? {
        let class = c.ability_pref_class(ab)?;
        pr.set_ptr(0x1d0, class);
        pr.set_ptr(0x1d8, class);
        pr.set_i32(0x1e0, c.i32(d, 0x90, "ability data+0x90 percent")?.wrapping_add(100));
    }
    if data_has_property(c, d, 0xc)? {
        pr.set_i32(0x1f8, c.i32(d, 0x60, "ability data+0x60 slow time")? / 64);
        pr.set_i32(0x1fc, c.i32(d, 0x64, "ability data+0x64 slow")?);
    }
    Ok(())
}
