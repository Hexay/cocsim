//! Picks the next object a chain attack hops to.
use super::chain::{Chain, ChainCalls};
use super::mem::{Ptr, R};
use super::object::{combat_getter, hitpoint_getter};
use super::target_tests::{disabled, is_wall, layer_test};
use super::vt::{box_point, x, y};

/// Squared distance between the nearest points of the two objects, using footprints for buildings.
fn metric(c: &mut impl ChainCalls, a: Ptr, b: Ptr) -> R<i32> {
    let (bx, by) = (x(c, b)?, y(c, b)?);
    let (px, py) = box_point(c, bx, by, a)?;
    let (qx, qy) = box_point(c, px, py, b)?;
    let dx = qx.wrapping_sub(px).clamp(-0x7fff, 0x7fff);
    let dy = qy.wrapping_sub(py).clamp(-0x7fff, 0x7fff);
    Ok(dy * dy + dx * dx)
}

/// The nearest candidate not yet hit and closer than the hop distance. Ties go to the higher max HP.
pub(super) fn hop_pick(c: &mut impl ChainCalls, combat: Ptr, from: Ptr, ch: &Chain) -> R<Ptr> {
    let (mut best, mut key, mut best_hp) = (0, i32::MAX, 0);
    for o in c.hop_candidates(combat)? {
        if disabled(c, o)? || is_wall(c, o)? || !layer_test(c, combat, o)? {
            continue;
        }
        if c.get_type(o)? == 1 {
            if c.i32(o, 0x144, "char+0x144")? >= 1 || c.i32(o, 0x148, "char+0x148")? >= 1 {
                continue;
            }
            let oc = combat_getter(c, o)?;
            if oc != 0 && (c.i32(oc, 0x278, "combat+0x278")? >= 1 || c.ptr(oc, 0x4a0, "combat+0x4a0")? != 0) {
                continue;
            }
        }
        if ch.hits.contains(&o) {
            continue;
        }
        let d = metric(c, from, o)?;
        if d < key {
            best_hp = max_hp(c, o)?;
            (best, key) = (o, d);
        } else if d == key {
            let h = max_hp(c, o)?;
            if best_hp < h {
                (best, best_hp) = (o, h);
            }
        }
    }
    Ok(if ch.distance.wrapping_mul(ch.distance) <= key { 0 } else { best })
}

fn max_hp(c: &mut impl ChainCalls, o: Ptr) -> R<i32> {
    let hp = hitpoint_getter(c, o)?;
    c.i32(hp, 0x1c, "hp+0x1c max hp")
}
