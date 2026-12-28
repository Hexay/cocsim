//! Debris spells: the nearest unused debris in the radius is used up, and each throws a projectile through the spell's
//! centre. Such a spell deals no damage of its own.
use super::ability_arrow::ArrowCalls;
use super::area_falloff::footprint_clamp;
use super::fire_aim::Projectile;
use super::mem::{Ptr, R, missing};
use super::object::hp_0_test;
use super::projectile_land::ProjCalls;
use super::shot::pdata;
use super::shot_object::{aim_at, construct, launch};
use super::spell_target::hit_overrides;
use super::spell_tick::{lv, scalar};
use super::target_tests::is_wall;
use super::vt::{x, y};

const CENTER: u64 = 0x230;
const COUNT_LIMIT: u64 = 0x238;
const PIERCE_RADIUS: i32 = 0x100;

/// True when the spell throws debris instead of hitting its area.
pub fn throws_debris(c: &mut impl ProjCalls, s: Ptr) -> R<bool> {
    let others = [(0x220, "DebrisProjectileFindNewTarget"), (0x228, "DebrisProjectileCenterNearestBuilding")];
    for (off, name) in others {
        if scalar(c, s, off, name)? != 0 {
            return missing("unsupported debris projectile at a new target");
        }
    }
    Ok(scalar(c, s, CENTER, "SpellData+0x230 DebrisProjectileCenter")? != 0)
}

pub fn throw_debris(c: &mut (impl ArrowCalls + ProjCalls), s: Ptr, damage: i32, radius: i32) -> R<()> {
    let gid = scalar(c, s, CENTER, "SpellData+0x230 DebrisProjectileCenter")? as u32;
    let limit = lv(c, s, COUNT_LIMIT, "SpellData+0x238 DebrisCountLimit")?;
    let at = (c.i32(s, 0x20, "spell+0x20 x")?, c.i32(s, 0x24, "spell+0x24 y")?);
    let mut near = Nearest::new(limit.max(0) as usize);
    for o in c.area_objects(false)? {
        if c.get_type(o)? != 0 || hp_0_test(c, o)? || is_wall(c, o)? || c.u8(o, 0x241, "building+0x241 consumed")? != 0 {
            continue;
        }
        let (px, py) = footprint_clamp(c, at.0, at.1, o)?;
        let (dx, dy) = (at.0.wrapping_sub(px), at.1.wrapping_sub(py));
        near.offer(dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)), o);
    }
    let pd = pdata(c, &Projectile { tracks: false, spread: 0, pull: false, gid, drawn: (0, 0) })?;
    for (d2, o) in near.heap {
        if d2 >= radius.wrapping_mul(radius) {
            continue;
        }
        c.consume_debris(o)?;
        let mut pr = construct(c, &pd, s)?;
        hit_overrides(c, s, &mut pr)?;
        aim_at(c, &mut pr, &pd, at, 0, false)?;
        pr.set_i32(0x238, PIERCE_RADIUS);
        pr.set_u8(0x281, 1);
        pr.set_i32(0x23c, 0);
        let from = (x(c, o)?, y(c, o)?);
        launch(c, &mut pr, &pd, s, from.0, from.1)?;
        pr.set_i32(0x198, damage);
        c.add_projectile(pr);
    }
    Ok(())
}

/// The `limit` nearest objects as a binary heap with the farthest first. The debris is used in heap order.
struct Nearest {
    limit: usize,
    heap: Vec<(i32, Ptr)>,
}

impl Nearest {
    fn new(limit: usize) -> Nearest {
        Nearest { limit, heap: Vec::new() }
    }

    fn offer(&mut self, d2: i32, o: Ptr) {
        let h = &mut self.heap;
        if h.len() < self.limit {
            h.push((d2, o));
            let mut i = h.len() - 1;
            while i > 0 && h[(i - 1) / 2].0 < h[i].0 {
                h.swap(i, (i - 1) / 2);
                i = (i - 1) / 2;
            }
        } else if h.first().is_some_and(|top| d2 < top.0) {
            h[0] = (d2, o);
            let mut i = 0;
            while 2 * i + 1 < h.len() {
                let left = 2 * i + 1;
                let child = if left + 1 < h.len() && h[left + 1].0 > h[left].0 { left + 1 } else { left };
                if h[child].0 <= h[i].0 {
                    break;
                }
                h.swap(i, child);
                i = child;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Nearest;

    #[test]
    fn keeps_the_nearest_with_the_farthest_first() {
        let mut n = Nearest::new(3);
        for (d, o) in [(50, 1), (10, 2), (40, 3), (90, 4), (20, 5), (30, 6)] {
            n.offer(d, o);
        }
        assert_eq!(n.heap[0], (30, 6));
        let mut d: Vec<i32> = n.heap.iter().map(|e| e.0).collect();
        d.sort();
        assert_eq!(d, [10, 20, 30]);
    }
}
