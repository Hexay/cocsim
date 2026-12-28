//! Picks the nearest enemy building of the class a unit was ordered to attack, then re-plans the path. A ruin can be
//! picked, in which case a non-siege unit drops the order.
use super::bucket::BucketCalls;
use super::mem::{Mem, Ptr, R};
use super::mover::clear_path;
use super::object::{hitpoint_getter, hp_0_test};
use super::path_plan::PlanCalls;
use super::price::d2;
use super::vt::{data_type, height, width};

/// Squared distance from a point to the object's whole-tile footprint.
pub(super) fn point_to_footprint(c: &mut impl Mem, obj: Ptr, px: i32, py: i32) -> R<i32> {
    let (x0, y0) = (c.i32(obj, 0x20, "obj+0x20 x")?, c.i32(obj, 0x24, "obj+0x24 y")?);
    let x1 = x0.wrapping_add(width(c, obj)?.wrapping_mul(0x200)).wrapping_sub(1);
    let y1 = y0.wrapping_add(height(c, obj)?.wrapping_mul(0x200)).wrapping_sub(1);
    let clamp = |p: i32, lo: i32, hi: i32| if p <= lo { lo } else if hi <= p { hi } else { p };
    Ok(d2((px, py), (clamp(px, x0, x1), clamp(py, y0, y1))))
}

/// Accepts an enemy building of the ordered type or, for a class order, one whose class is that class or a child of it.
/// Hitpoints are not checked.
fn passes(c: &mut (impl PlanCalls + BucketCalls), obj: Ptr, cls: Ptr, by_class: bool, team: Option<i32>) -> R<bool> {
    if c.get_type(obj)? != 0 {
        return Ok(false);
    }
    let data = c.ptr(obj, 0x18, "obj+0x18 data")?;
    let ok = if by_class { c.data_class_is(data, 0x370, cls)? } else { c.same_data(data, cls)? };
    if !ok {
        return Ok(false);
    }
    let hp = hitpoint_getter(c, obj)?;
    Ok(team.is_none() || hp == 0 || Some(c.i32(hp, 0x14, "hp+0x14 team")?) != team)
}

/// The first passing building at the least squared footprint distance.
fn nearest(c: &mut (impl PlanCalls + BucketCalls), owner: Ptr, cls: Ptr) -> R<Ptr> {
    let list = c.side_buildings(owner)?;
    let by_class = data_type(c, cls)? == 6;
    let own = hitpoint_getter(c, owner)?;
    let team = if own == 0 { None } else { Some(c.i32(own, 0x14, "hp+0x14 team")?) };
    let (px, py) = (c.i32(owner, 0x20, "obj+0x20 x")?, c.i32(owner, 0x24, "obj+0x24 y")?);
    let (mut best, mut pick) = (i32::MAX, 0);
    for obj in list {
        if !passes(c, obj, cls, by_class, team)? {
            continue;
        }
        let d = point_to_footprint(c, obj, px, py)?;
        if d < best {
            (best, pick) = (d, obj);
        }
    }
    Ok(pick)
}

pub fn order_pick(c: &mut (impl PlanCalls + BucketCalls), mov: Ptr, siege: bool) -> R<()> {
    let owner = c.ptr(mov, 8, "mov+0x8 owner")?;
    c.write(mov + 0x19b, 1, 0, "mov+0x19b chasing")?;
    c.write(mov + 0x1a1, 1, 0, "mov+0x1a1 straight")?;
    clear_path(c, mov)?;
    let cls = c.ptr(mov, 0x170, "mov+0x170 order source")?;
    let n = nearest(c, owner, cls)?;
    if n == 0 || (!siege && !hp_0_test(c, n)?) {
        c.write(mov + 0x170, 8, 0, "mov+0x170 order source")?;
    } else {
        c.write(mov + 0x178, 8, n, "mov+0x178 explicit order")?;
        c.write(mov + 0x1a0, 1, 1, "mov+0x1a0 order active")?;
        c.write(mov + 0x1a1, 1, 1, "mov+0x1a1 straight")?;
    }
    c.replan(mov)
}
