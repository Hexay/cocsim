//! Tile map helpers for goal selection: finding a passable point, testing a line for walls and comparing walled rooms.
use super::astar::{AstarCalls, Tile, passable};
use super::astar::walls::tile_wall;
use super::mem::{Ptr, R};
use super::object::hp_0_test;
use super::vt;

/// Steps from `a` toward `b` to the first passable point within `lim`.
pub fn walk_to_passable(c: &mut impl AstarCalls, a: (i32, i32), b: (i32, i32), lim: i32) -> R<Option<(i32, i32)>> {
    let (dx, dy) = (b.0.wrapping_sub(a.0), b.1.wrapping_sub(a.1));
    let ((sx, sy), n) = dda(dx, dy, 0x40);
    let (mut p, mut acc) = (a, 0u32);
    for _ in 0..n.max(0) {
        if passable(c, p.0 >> 8, p.1 >> 8)? {
            return Ok(Some(p));
        }
        acc = acc.wrapping_add(sy.wrapping_mul(sy) as u32).wrapping_add(sx.wrapping_mul(sx) as u32);
        if (lim.wrapping_mul(lim) as u32) < acc {
            return Ok(None);
        }
        p = (p.0.wrapping_add(sx), p.1.wrapping_add(sy));
    }
    Ok(passable(c, b.0 >> 8, b.1 >> 8)?.then_some(b))
}

/// The DDA step (major ±`unit`, minor Δminor·unit / |Δmajor|, C division) and the step count Δmajor / step.
fn dda(dx: i32, dy: i32, unit: i32) -> ((i32, i32), i32) {
    let (ax, ay) = (dx.wrapping_abs(), dy.wrapping_abs());
    let sign = |d: i32| if d > 0 { unit } else { -unit };
    let div = |a: i32, b: i32| if b == 0 { 0 } else { a.wrapping_div(b) };
    if ay < ax {
        let sx = sign(dx);
        ((sx, div(dy.wrapping_mul(unit), ax)), div(dx, sx))
    } else if ax < ay {
        let sy = sign(dy);
        ((div(dx.wrapping_mul(unit), ay), sy), div(dy, sy))
    } else {
        let sx = sign(dx);
        ((sx, sign(dy)), div(dx, sx))
    }
}

/// Whether a standing wall lies on the line from `a` to `b`.
pub fn hits(c: &mut impl AstarCalls, a: (i32, i32), b: (i32, i32)) -> R<bool> {
    let ((sx, sy), n) = dda(b.0.wrapping_sub(a.0), b.1.wrapping_sub(a.1), 0x100);
    let mut p = a;
    for _ in 0..n.max(0) {
        if wall_tile(c, p.0 >> 9, p.1 >> 9)? {
            return Ok(true);
        }
        p = (p.0.wrapping_add(sx), p.1.wrapping_add(sy));
    }
    wall_tile(c, b.0 >> 9, b.1 >> 9)
}

fn wall_tile(c: &mut impl AstarCalls, tx: i32, ty: i32) -> R<bool> {
    let (w, h) = c.map_size()?;
    if !(tx < w && (tx | ty) >= 0 && ty < h) {
        return Ok(false);
    }
    if c.tile(tx, ty)?.flags & 5 == 4 {
        return Ok(true);
    }
    let o = tile_wall(c, tx, ty)?;
    Ok(o != 0 && hp_0_test(c, o)? && c.i32(o, 0x120, "wall+0x120 jumped")? < 1)
}

/// Tile rooms: +4 bounded by every fully blocked tile with +0xb bit0 clear, +6 by those that are not walls (bit 1,
/// emulated as bit 2 clear). Ids are only compared, so any labelling of the 8-connected components serves.
pub struct Rooms {
    w: i32,
    h: i32,
    walls: Vec<u16>,
    solids: Vec<u16>,
}

impl Rooms {
    pub fn of(w: i32, h: i32, tiles: &[Tile]) -> Self {
        let kind: Vec<u8> = tiles.iter()
            .map(|t| if t.mask & 0xf != 0xf || t.flags & 1 != 0 { 0 } else if t.flags & 4 != 0 { 1 } else { 2 }).collect();
        Self { w, h, walls: label(&kind, w as usize, 1), solids: label(&kind, w as usize, 2) }
    }

    pub fn at(&self, tx: i32, ty: i32) -> Option<(u16, u16)> {
        (tx < self.w && (tx | ty) >= 0 && ty < self.h).then(|| {
            let i = (tx + ty * self.w) as usize;
            (self.walls[i], self.solids[i])
        })
    }
}

pub fn same_room(c: &mut impl AstarCalls, combat: Ptr, obj: Ptr) -> R<bool> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let (a, b) = ((vt::x(c, owner)? >> 9, vt::y(c, owner)? >> 9), (vt::x(c, obj)? >> 9, vt::y(c, obj)? >> 9));
    let rooms = c.rooms()?;
    Ok(match (rooms.at(a.0, a.1), rooms.at(b.0, b.1)) {
        (Some(p), Some(q)) => p.0 == q.0,
        _ => false,
    })
}

fn find(p: &mut [u16], mut i: usize) -> usize {
    while p[i] as usize != i {
        p[i] = p[p[i] as usize];
        i = p[i] as usize;
    }
    i
}

/// 8-connected labels of the tiles with `kind < block` (raster union-find); blockers get u16::MAX.
fn label(kind: &[u8], w: usize, block: u8) -> Vec<u16> {
    let n = kind.len();
    let mut p: Vec<u16> = (0..n).map(|i| i as u16).collect();
    for i in 0..n {
        if kind[i] >= block {
            continue;
        }
        let (x, y) = (i % w, i / w);
        let near = [(x > 0).then(|| i - 1), (y > 0).then(|| i - w), (x > 0 && y > 0).then(|| i - w - 1),
                    (x + 1 < w && y > 0).then(|| i - w + 1)];
        for j in near.into_iter().flatten() {
            if kind[j] < block {
                let (a, b) = (find(&mut p, i), find(&mut p, j));
                if a != b {
                    p[a.max(b)] = a.min(b) as u16;
                }
            }
        }
    }
    (0..n).map(|i| if kind[i] >= block { u16::MAX } else { find(&mut p, i) as u16 }).collect()
}
