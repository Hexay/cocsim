//! The target of an ability's cast spell: the nearest valid enemy building of the preferred class, else the nearest
//! non-wall one.
use super::bucket::{BucketCalls, prefer_helper};
use super::mem::{Ptr, R};
use super::object::{combat_getter, hitpoint_getter, hp_0_test};
use super::order_pick::point_to_footprint;
use super::path_plan::PlanCalls;
use super::target_tests::{cloaked, disabled, is_wall};

/// Returns 0 when there is no target and so no cast.
pub fn cast_target(c: &mut (impl PlanCalls + BucketCalls), ab: Ptr) -> R<Ptr> {
    let d = c.ptr(ab, 0x18, "ability+0x18 data")?;
    let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
    let cls = c.ptr(d, 0x170, "ability data+0x170 CastSpellTarget")?;
    let t = nearest(c, owner, cls)?;
    if t != 0 || cls == 0 {
        return Ok(t);
    }
    nearest(c, owner, 0)
}

fn nearest(c: &mut (impl PlanCalls + BucketCalls), owner: Ptr, cls: Ptr) -> R<Ptr> {
    let own = hitpoint_getter(c, owner)?;
    let team = if own == 0 { None } else { Some(c.i32(own, 0x14, "hp+0x14 team")?) };
    let (px, py) = (c.i32(owner, 0x20, "char+0x20 x")?, c.i32(owner, 0x24, "char+0x24 y")?);
    let (mut best, mut pick) = (i32::MAX, 0);
    for obj in c.side_buildings(owner)? {
        if !passes(c, obj, cls, team)? {
            continue;
        }
        let d = point_to_footprint(c, obj, px, py)?;
        if d < best {
            (best, pick) = (d, obj);
        }
    }
    Ok(pick)
}

fn passes(c: &mut impl BucketCalls, obj: Ptr, cls: Ptr, team: Option<i32>) -> R<bool> {
    if c.get_type(obj)? != 0 {
        return Ok(false);
    }
    if let Some(t) = team {
        let hp = hitpoint_getter(c, obj)?;
        if hp != 0 && c.i32(hp, 0x14, "hp+0x14 team")? == t {
            return Ok(false);
        }
    }
    if !hp_0_test(c, obj)? {
        return Ok(false);
    }
    let combat = combat_getter(c, obj)?;
    if combat != 0 && (c.i32(combat, 0x278, "combat+0x278")? > 0 || c.ptr(combat, 0x4a0, "combat+0x4a0")? != 0) {
        return Ok(false);
    }
    if cloaked(c, obj)? || disabled(c, obj)? {
        return Ok(false);
    }
    if cls == 0 { Ok(!is_wall(c, obj)?) } else { prefer_helper(c, cls, obj) }
}
