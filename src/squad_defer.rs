//! Squad hit limits for area damage: hits on limited squads are held back, sorted by distance, and only as many per
//! squad as the limit allows take damage.
use super::mem::{Mem, Ptr, R};
use super::object::{combat_getter, hitpoint_getter};
use super::pierce_victim::pierce_group_limit;
use super::vt::{x, y};

#[derive(Default)]
pub struct Squads {
    deferred: Vec<(i32, i32, Ptr)>,
    hits: Vec<(i32, i32)>,
}

impl Squads {
    /// Returns true when the hit on `obj` is deferred.
    pub fn defer(&mut self, c: &mut impl Mem, at: (i32, i32), damage: i32, team: i32, obj: Ptr) -> R<bool> {
        if damage < 1 || c.get_type(obj)? != 1 {
            return Ok(false);
        }
        let hp = hitpoint_getter(c, obj)?;
        if hp == 0 || c.i32(hp, 0x14, "hp+0x14 team")? == team || pierce_group_limit(c, obj)? < 1 {
            return Ok(false);
        }
        let combat = combat_getter(c, obj)?;
        if combat != 0
            && (c.i32(combat, 0x278, "combat+0x278")? >= 1 || c.ptr(combat, 0x4a0, "combat+0x4a0")? != 0) {
            return Ok(false);
        }
        let key = c.i32(obj, 0x30, "obj+0x30 gid")?;
        let (dx, dy) = (at.0.wrapping_sub(x(c, obj)?), at.1.wrapping_sub(y(c, obj)?));
        let d2 = dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy));
        let at = self.deferred.iter().rposition(|&(d, k, _)| d < d2 || (d == d2 && k < key)).map_or(0, |i| i + 1);
        self.deferred.insert(at, (d2, key, obj));
        Ok(true)
    }

    /// The deferred objects in hit order; the hit counts stay for `admit`.
    pub fn take(&mut self) -> Vec<Ptr> {
        std::mem::take(&mut self.deferred).into_iter().map(|(_, _, o)| o).collect()
    }

    /// Returns false once the squad has taken its limit of hits.
    pub fn admit(&mut self, c: &mut impl Mem, obj: Ptr) -> R<bool> {
        let limit = pierce_group_limit(c, obj)?;
        if limit < 1 {
            return Ok(true);
        }
        let squad = c.i32(obj, 0x1f0, "char+0x1f0 squad")?;
        if let Some(e) = self.hits.iter_mut().find(|e| e.0 == squad) {
            if e.1 >= limit {
                return Ok(false);
            }
            e.1 += 1;
            return Ok(true);
        }
        self.hits.push((squad, 1));
        Ok(true)
    }
}
