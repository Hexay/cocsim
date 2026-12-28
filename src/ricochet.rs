//! Ricochet: picking the next target of a bouncing projectile and relaunching it, for new shots and shots in flight.
use super::area_hit::AreaCalls;
use super::mem::{Ptr, R, missing};
use super::shot::ShotCalls;
use super::object::{combat_getter, hitpoint_getter};
use super::projectile_land::ProjCalls;
use super::shot_object::{NEW_HIT_LIST, PData, Proj, aim_track, data_of, launch, load, store};
use super::range::level_index;
use super::step::is_siege;
use super::target_tests::{cloaked, disabled, hits_both_layers, is_wall};
use super::valid::{ValidCalls, healer_data};
use super::vt::{box_point, flies, x, y};

pub trait BounceCalls: AreaCalls + ValidCalls {}
impl<T: AreaCalls + ValidCalls> BounceCalls for T {}

/// The projectile words the pick reads.
pub struct Bounce<'a> {
    /// +0x20 / +0x24
    pub at: (i32, i32),
    /// +0x158
    pub shooter: Ptr,
    /// +0x168
    pub target: Ptr,
    /// +0x198
    pub dmg: i32,
    /// +0x1c8
    pub team: i32,
    /// +0x1e8
    pub layer: i32,
    /// +0x1d0 class pair, +0x2c0 ability preference
    pub pref: Ptr,
    pub pref2: Ptr,
    /// +0x258: None when not allocated
    pub bounced: Option<&'a [Ptr]>,
    /// data +0xc8 MaxBounceDistance², or i32::MAX for the unbounded call
    pub range2: i32,
}

/// The pick: the target, and the last footprint point written to +0x178 (first bounce off buildings).
pub struct Pick {
    pub target: Ptr,
    pub box_point: Option<(i32, i32)>,
}

/// The nearest passing building (preferred class first), else the nearest passing character.
pub fn pick(c: &mut impl BounceCalls, b: &Bounce, exclude: &[Ptr]) -> R<Pick> {
    let pref = if b.pref2 != 0 && b.bounced.is_some() { b.pref2 } else { b.pref };
    let again = b.bounced.is_some_and(|l| !l.is_empty());
    let chars = c.area_objects(true)?;
    let buildings: Vec<Ptr> = c.area_objects(false)?.into_iter().filter(|o| !chars.contains(o)).collect();
    let (mut best_pref, mut pref_d) = (0, i32::MAX);
    let (mut best, mut best_d) = (0, i32::MAX);
    let mut last_box = None;
    for obj in buildings {
        if exclude.contains(&obj) || !candidate(c, b, obj)? {
            continue;
        }
        let d = dist2(c, b, obj, again, &mut last_box)?;
        if b.range2 < d {
            continue;
        }
        let preferred = super::bucket::prefer_helper(c, pref, obj)?;
        if (best_d < d && !preferred) || pref_d < d {
            continue;
        }
        if preferred {
            (best_pref, pref_d) = (obj, d);
        }
        (best, best_d) = (obj, d);
    }
    for obj in chars {
        if exclude.contains(&obj) || !candidate(c, b, obj)? {
            continue;
        }
        let d = dist2(c, b, obj, again, &mut last_box)?;
        if d <= b.range2 && !(best_d < d || pref_d < d) {
            (best, best_d) = (obj, d);
        }
    }
    Ok(Pick { target: if best_pref != 0 { best_pref } else { best }, box_point: last_box })
}

/// A projectile in flight bounces off its target with reduced damage and will not return to it.
pub fn contact_bounce(c: &mut impl ProjCalls, p: Ptr, t: Ptr) -> R<()> {
    let list = c.ptr(p, 0x258, "proj+0x258 bounced-to list")?;
    if list == 0 {
        return missing("bounce without a bounced-to list");
    }
    let mut members = c.ptr_list(list, 0, 0xc, "proj+0x258 bounced-to list")?;
    let n = members.len() as i32;
    if n >= c.i32(list, 8, "proj+0x258 list capacity")? {
        return missing("unsupported bounced-to list grow");
    }
    let data = c.ptr(list, 0, "proj+0x258 list data")?;
    c.write(data + 8 * n as u64, 8, t, "proj+0x258 bounced-to entry")?;
    c.set_i32(list, 0xc, n + 1, "proj+0x258 list count")?;
    members.push(t);
    let def = c.ptr(p, 0x18, "proj+0x18 data")?;
    let cut = c.i32(def, 0x110, "ProjectileData+0x110 BounceDamageReductionPercent")?;
    let dmg = c.i32(p, 0x198, "proj+0x198 damage")?;
    c.set_i32(p, 0x198, (100 - cut).wrapping_mul(dmg) / 100, "proj+0x198 damage (bounce)")?;
    in_flight(c, p, def, &members)?;
    let stop = c.i32(def, 0x98, "ProjectileData+0x98 StopToTargetTime")?;
    c.set_i32(p, 0x234, stop, "proj+0x234 start delay (bounce)")
}

/// The ricochet on an image projectile: its words are taken into a `Proj`, re-aimed and relaunched there, and the
/// changed words written back.
fn in_flight(c: &mut impl ProjCalls, p: Ptr, def: Ptr, bounced: &[Ptr]) -> R<()> {
    let old = load(c, p)?;
    let mut pr = Proj(old.0.clone());
    let shooter = pr.ptr(0x158);
    if shooter == 0 {
        return Ok(());
    }
    let b = Bounce {
        at: pr.pair(0x20), shooter, target: pr.ptr(0x168), dmg: pr.i32(0x198), team: pr.i32(0x1c8),
        layer: pr.i32(0x1e8), pref: pr.ptr(0x1d0), pref2: pr.ptr(0x2c0), bounced: Some(bounced),
        range2: c.i32(def, 0xc8, "ProjectileData+0xc8 MaxBounceDistance²")?,
    };
    let got = pick(c, &b, &[])?;
    if got.target == 0 {
        return Ok(());
    }
    let pd = data_of(c, &pr)?;
    apply(c, &mut pr, &pd, &got, b.at, shooter)?;
    if pr.ptr(0x290) == NEW_HIT_LIST {
        return missing("unsupported hit-once list of a relaunched projectile");
    }
    store(c, p, &old, &pr)
}

/// Re-aims the projectile at the picked target with one bounce fewer and relaunches it.
pub fn apply(c: &mut impl ShotCalls, pr: &mut Proj, pd: &PData, got: &Pick, at: (i32, i32), shooter: Ptr) -> R<()> {
    if let Some(v) = got.box_point {
        pr.set_pair(0x178, v);
    }
    let left = pr.i32(0x254);
    if left > 0 {
        pr.set_i32(0x254, left - 1);
    }
    pr.set_u8(0x1e4, 0);
    aim_track(c, pr, pd, at, pr.i32(0x254), got.target)?;
    launch(c, pr, pd, shooter, at.0, at.1)
}

/// Squared distance to the object's centre, or for a building before any bounce to the nearest point of its footprint.
fn dist2(c: &mut impl BounceCalls, b: &Bounce, obj: Ptr, again: bool, last_box: &mut Option<(i32, i32)>) -> R<i32> {
    let (px, py) = if again || c.get_type(obj)? != 0 {
        (x(c, obj)?, y(c, obj)?)
    } else {
        let p = box_point(c, b.at.0, b.at.1, obj)?;
        *last_box = Some(p);
        p
    };
    let (dx, dy) = (b.at.0.wrapping_sub(px), b.at.1.wrapping_sub(py));
    Ok(dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)))
}

fn candidate(c: &mut impl BounceCalls, b: &Bounce, obj: Ptr) -> R<bool> {
    if obj == b.target {
        return Ok(false);
    }
    let hp = hitpoint_getter(c, obj)?;
    if hp == 0 {
        return Ok(false);
    }
    let hpv = c.hp_i32(hp, super::hit::HP, "hp+0x20 hp")?;
    if hpv == 0 {
        return Ok(false);
    }
    if c.get_type(obj)? == 0 && (disabled(c, obj)? || is_wall(c, obj)? || b.dmg < 0) {
        return Ok(false);
    }
    // Another team and alive.
    let foe = c.i32(hp, 0x14, "hp+0x14 team")? != b.team && hpv > 0;
    let sc = combat_getter(c, b.shooter)?;
    let heals = if sc == 0 {
        if !foe {
            return Ok(false);
        }
        false
    } else {
        // Negative damage means the shot heals.
        let dmg = c.damage_0(sc)?;
        if foe == (dmg <= 0 && healer_data(c, sc)?) {
            return Ok(false);
        }
        dmg < 0
    };
    if obj == b.shooter || (!heals && cloaked(c, obj)?) {
        return Ok(false);
    }
    let oc = combat_getter(c, obj)?;
    if oc != 0 && (c.i32(oc, 0x278, "combat+0x278")? > 0 || c.ptr(oc, 0x4a0, "combat+0x4a0")? != 0) {
        return Ok(false);
    }
    if !layer_ok(c, b, sc, obj)? || b.bounced.is_some_and(|l| l.contains(&obj)) {
        return Ok(false);
    }
    Ok(!(b.dmg < 0 && is_siege(c, obj)?))
}

/// Uses the shooter's air and ground targeting, else the projectile's layer. A target on both layers always passes.
fn layer_ok(c: &mut impl BounceCalls, b: &Bounce, sc: Ptr, obj: Ptr) -> R<bool> {
    let fl = flies(c, obj)?;
    let (air, ground) = if sc == 0 {
        (b.layer != 1, b.layer != 0)
    } else {
        let owner = c.ptr(sc, 8, "combat+0x8 owner")?;
        let level = c.ptr(owner, 8, "obj+0x8 level")?;
        let li = level_index(c, level)?;
        let alt = (c.i32(sc, 0x2ac, "combat+0x2ac alt bits")? as u32).wrapping_shr(li as u32 & 0x1f) & 1 != 0;
        let d = c.ptr(sc, 0x18, "combat+0x18 data")?;
        let off = if alt { 6 } else { 0 };
        (c.u8(d, 0xd1 + off, "data+0xd1 AirTargets")? != 0, c.u8(d, 0xd2 + off, "data+0xd2 GroundTargets")? != 0)
    };
    if fl {
        return Ok(air || hits_both_layers(c, obj)?);
    }
    Ok(ground || hits_both_layers(c, obj)?)
}
