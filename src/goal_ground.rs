//! Finds where a ground unit should stand to attack: candidate points around the target are generated and scored, with
//! a fallback when all are invalid.
use super::astar::AstarCalls;
use super::fire_aim::set_length;
use super::goal_map::walk_to_passable;
use super::goal_score::{Ctx, len_sq, score, special_mode};
use super::mem::{Ptr, R};
use super::mover::atan2deg;
use super::object::combat_getter;
use super::target_tests::is_wall;
use super::vt::{height, inset, width, x, y};
use crate::client_trig::sin1024;

const G_RANDOM_FIRST: u64 = 0x90;
const G_MORE_ARCS: u64 = 0x661;
const G_SEGMENTS: u64 = 0x662;

struct Gen {
    x: Ctx,
    h: (i32, i32),
    res: [i32; 8],
    ti: [i32; 8],
    no_free: [bool; 8],
    all_invalid: bool,
}

impl Gen {
    fn eval(&mut self, c: &mut impl AstarCalls, d: (i32, i32), arc: bool) -> R<i32> {
        let r = score(c, &self.x, d, arc)?;
        if r != 1 {
            self.all_invalid = false;
        }
        Ok(r)
    }

    fn tile_of(&self, d: (i32, i32)) -> i32 {
        (self.x.c.0.wrapping_add(d.0) >> 9).wrapping_mul(50).wrapping_add(self.x.c.1.wrapping_add(d.1) >> 9)
    }

    /// The gap point `b` is added only when it and the previous point both failed, except for some pairs on walls.
    fn step(&mut self, c: &mut impl AstarCalls, a: (i32, i32), idx: usize, b: (i32, i32), arc: bool) -> R<()> {
        let r = self.eval(c, a, arc)?;
        let t = self.tile_of(a);
        if r != 0 && self.res[idx] != 0 {
            let tb = self.tile_of(b);
            if !(r == 2 && self.res[idx] == 2 && (tb == t || tb == self.ti[idx])) {
                self.eval(c, b, arc)?;
            }
        } else if r == 0 {
            self.no_free[idx] = false;
        }
        (self.res[idx], self.ti[idx]) = (r, t);
        Ok(())
    }

    fn single(&mut self, c: &mut impl AstarCalls, d: (i32, i32), idxs: [usize; 2]) -> R<()> {
        let r = self.eval(c, d, false)?;
        for i in idxs {
            self.res[i] = r;
            if r == 0 {
                self.no_free[i] = false;
            }
        }
        Ok(())
    }

    fn edges(&mut self, c: &mut impl AstarCalls) -> R<()> {
        let ((hx, hy), r) = (self.h, self.x.r);
        let (mut nx, mut ny, mut ox, mut oy) = ((hx + 256) / 256, (hy + 256) / 256, 0x80, 0x80);
        let (ty, tx) = (hy + r, hx + r);
        if nx % 2 != 0 {
            self.single(c, (0, ty), [1, 2])?;
            self.single(c, (0, -ty), [5, 6])?;
            (nx, ox) = (nx - 1, 0x180);
        }
        if ny % 2 != 0 {
            self.single(c, (tx, 0), [0, 7])?;
            self.single(c, (-tx, 0), [3, 4])?;
            (ny, oy) = (ny - 1, 0x180);
        }
        for k in 0..nx / 2 {
            let x = ox + 0x200 * k;
            self.step(c, (x, ty), 1, (x - 0x100, ty), false)?;
            self.step(c, (-x, ty), 2, (-x + 0x100, ty), false)?;
            self.step(c, (-x, -ty), 5, (-x + 0x100, -ty), false)?;
            self.step(c, (x, -ty), 6, (x - 0x100, -ty), false)?;
        }
        for k in 0..ny / 2 {
            let y = oy + 0x200 * k;
            self.step(c, (tx, y), 0, (tx, y - 0x100), false)?;
            self.step(c, (-tx, y), 3, (-tx, y - 0x100), false)?;
            self.step(c, (-tx, -y), 4, (-tx, -y + 0x100), false)?;
            self.step(c, (tx, -y), 7, (tx, -y + 0x100), false)?;
        }
        Ok(())
    }

    /// Two 45 degree arcs per corner, then the corner gap points.
    fn arcs(&mut self, c: &mut impl AstarCalls) -> R<()> {
        let ((hx, hy), r) = (self.h, self.x.r);
        let (half, unit) = if c.global_u8(G_MORE_ARCS)? != 0 { (0x80, 0x100) } else { (0x100, 0x200) };
        let n = ((r * 785 / 1000 + half) / unit).max(1);
        let s = 450 / n;
        let mut a = s / 2;
        let rs = |deg: i32| r.wrapping_mul(sin1024(deg as u32) as i32) / 1024;
        for _ in 0..n {
            let (t1, t0) = (a / 10, (a - s / 2).max(1) / 10);
            let (c1, s1, c0, s0) = (rs(t1 + 90), rs(t1), rs(t0 + 90), rs(t0));
            let pts = [
                ((hx + c1, hy + s1), (hx + c0, hy + s0)),
                ((hx + s1, hy + c1), (hx + s0, hy + c0)),
                ((-hx - s1, hy + c1), (-hx - s0, hy + c0)),
                ((-hx - c1, hy + s1), (-hx - c0, hy + s0)),
                ((-hx - c1, -hy - s1), (-hx - c0, -hy - s0)),
                ((-hx - s1, -hy - c1), (-hx - s0, -hy - c0)),
                ((hx + s1, -hy - c1), (hx + s0, -hy - c0)),
                ((hx + c1, -hy - s1), (hx + c0, -hy - s0)),
            ];
            for (idx, (p1, p0)) in pts.into_iter().enumerate() {
                self.step(c, p1, idx, p0, true)?;
            }
            a += s;
        }
        let d = r * 724 / 1024;
        for ((sx, sy), (i, j)) in [((1, 1), (0, 1)), ((-1, 1), (2, 3)), ((-1, -1), (4, 5)), ((1, -1), (6, 7))] {
            let (ri, rj) = (self.res[i], self.res[j]);
            let p = (sx * (hx + d), sy * (hy + d));
            let corner = self.tile_of(p);
            if ri != 0 && rj != 0 && !(ri == 2 && rj == 2 && (corner == self.ti[i] || corner == self.ti[j])) {
                self.eval(c, p, true)?;
            }
        }
        Ok(())
    }

    /// When no free candidate lies in the unit's own octant, tries the point on the box facing the unit.
    fn toward_unit(&mut self, c: &mut impl AstarCalls) -> R<()> {
        let (u, cc) = (self.x.unit, self.x.c);
        if c.global_u8(G_SEGMENTS)? == 0 || !self.no_free[(atan2deg((u.0 - cc.0, u.1 - cc.1)) / 45) as usize] {
            return Ok(());
        }
        let (lo, hi) = ((cc.0 - self.h.0, cc.1 - self.h.1), (cc.0 + self.h.0, cc.1 + self.h.1));
        let p = (if lo.0 < u.0 { u.0.min(hi.0) } else { lo.0 }, if lo.1 < u.1 { u.1.min(hi.1) } else { lo.1 });
        let mut v = (u.0 - p.0, u.1 - p.1);
        if self.x.r.wrapping_mul(self.x.r) < len_sq(v) {
            v = set_length(v, self.x.r);
        }
        if let Some(q) = walk_to_passable(c, (v.0 + p.0, v.1 + p.1), p, self.x.r)? {
            self.eval(c, (q.0 - cc.0, q.1 - cc.1), false)?;
        }
        Ok(())
    }
}

/// Returns true when a goal was set.
pub fn ground_goal(c: &mut impl AstarCalls, mov: Ptr, t: Ptr, r: i32) -> R<bool> {
    let owner = c.ptr(mov, 8, "mov+0x8 owner")?;
    let combat = combat_getter(c, owner)?;
    let quiet = is_wall(c, t)? || c.u8(mov, 0x1a2, "mov+0x1a2 AvoidNoise")? != 0
        || (c.i32(combat, 0x240, "combat+0x240 targets taken")? == 0 && c.global_u8(G_RANDOM_FIRST)? == 0)
        || c.ptr(combat, 0x498, "combat+0x498 master")? != 0;
    c.set_i32(mov, 0x15c, if quiet { 0 } else { 7 }, "mov+0x15c noise mask")?;
    c.write(mov + 0x140, 8, i64::MAX as u64, "mov+0x140 best score")?;
    set_goal(c, mov, (-1, -1))?;
    let m = inset(c, t)?;
    let h = (width(c, t)?.wrapping_sub(m) * 0x100, height(c, t)?.wrapping_sub(m) * 0x100);
    let over = c.i32(combat, 0x168, "combat+0x168")? > 0 || c.i32(combat, 0x38c, "combat+0x38c")? > 0;
    let (base, off) = if over { (combat, 0x390) } else { (mov, 0x70) };
    let unit = (c.i32(base, off, "unit point x")?, c.i32(base, off + 4, "unit point y")?);
    let x = Ctx { mov, owner, t, r, unit, c: (x(c, t)?, y(c, t)?), rooms: c.rooms()?, heat: Default::default() };
    let mut g = Gen { x, h, res: [0; 8], ti: [-1; 8], no_free: [true; 8], all_invalid: true };
    g.edges(c)?;
    g.arcs(c)?;
    g.toward_unit(c)?;
    if g.all_invalid {
        fallback(c, mov, owner, t, r, h)?;
    }
    Ok(c.i32(mov, 0x138, "mov+0x138 goal")? != -1)
}

fn set_goal(c: &mut impl AstarCalls, mov: Ptr, g: (i32, i32)) -> R<()> {
    c.set_i32(mov, 0x138, g.0, "mov+0x138 goal")?;
    c.set_i32(mov, 0x13c, g.1, "mov+0x13c goal")
}

/// All candidates invalid: the box point nearest the character, pushed out toward it by at most R, walked back to
/// a passable subtile (scratch +0x148 / +0x14c).
fn fallback(c: &mut impl AstarCalls, mov: Ptr, owner: Ptr, t: Ptr, r: i32, h: (i32, i32)) -> R<()> {
    let level = c.ptr(owner, 8, "obj+0x8 level")?;
    if special_mode(c, level)? {
        return set_goal(c, mov, (-1, -1));
    }
    let o = (x(c, owner)?, y(c, owner)?);
    let (tx, ty) = (x(c, t)?, y(c, t)?);
    // The x upper bound is the center plus the half width, and `lo` wins if the bounds cross.
    let clamp = |v: i32, lo: i32, hi: i32| if v <= lo { lo } else if hi <= v { hi } else { v };
    let p = (clamp(o.0, tx.wrapping_sub(h.0), ty.wrapping_add(h.0)), clamp(o.1, ty.wrapping_sub(h.1), ty.wrapping_add(h.1)));
    let mut v = (o.0.wrapping_sub(p.0), o.1.wrapping_sub(p.1));
    if r.wrapping_mul(r) < len_sq(v) {
        v = set_length(v, r);
    }
    let q = (v.0.wrapping_add(p.0), v.1.wrapping_add(p.1));
    c.set_i32(mov, 0x148, q.0, "mov+0x148")?;
    c.set_i32(mov, 0x14c, q.1, "mov+0x14c")?;
    let g = walk_to_passable(c, q, p, r)?;
    if let Some(g) = g {
        c.set_i32(mov, 0x148, g.0, "mov+0x148")?;
        c.set_i32(mov, 0x14c, g.1, "mov+0x14c")?;
    }
    set_goal(c, mov, g.unwrap_or((-1, -1)))
}
