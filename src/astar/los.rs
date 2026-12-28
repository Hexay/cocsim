//! Line of sight tests over the subtile mask.
use super::tile::{sub_clear, tile_at};
use super::{AstarCalls, Pf};
use crate::mem::R;

/// `1` toward b, else `−1` (also on a zero axis), as the client's direction words.
fn dir(a: i32, b: i32) -> i32 {
    if b.wrapping_sub(a) != 0 && a <= b { 1 } else { -1 }
}

fn cell_open(c: &mut impl AstarCalls, x: i32, y: i32) -> R<bool> {
    Ok(match tile_at(c, x >> 1, y >> 1)? {
        Some(t) => sub_clear(t, x & 1 | (y & 1) << 1),
        None => false,
    })
}

/// Walks the subtiles a segment crosses in order of crossing time.
fn traversal(c: &mut impl AstarCalls, a: (i32, i32), b: (i32, i32)) -> R<bool> {
    let (sy, sx) = (dir(a.1, b.1), dir(a.0, b.0));
    let (adx, ady) = (b.0.wrapping_sub(a.0).wrapping_abs(), b.1.wrapping_sub(a.1).wrapping_abs());
    let (mut x, mut y) = (a.0 >> 8, a.1 >> 8);
    let n = ((b.0 >> 8) - x).wrapping_abs() + ((b.1 >> 8) - y).wrapping_abs();
    let mut fy = ((a.1 & 0xff) * 10000) >> 8;
    let mut fx = ((a.0 & 0xff) * 10000) >> 8;
    if a.1 <= b.1 {
        fy = 10000 - fy;
    }
    if a.0 <= b.0 {
        fx = 10000 - fx;
    }
    let mut err = fy.wrapping_mul(adx).wrapping_sub(ady.wrapping_mul(fx));
    let mut left = n + 2;
    loop {
        if !cell_open(c, x, y)? {
            return Ok(false);
        }
        left -= 1;
        if err < 1 {
            y = y.wrapping_add(sy);
            err = err.wrapping_add(adx.wrapping_mul(10000));
        } else {
            x = x.wrapping_add(sx);
            err = err.wrapping_sub(ady.wrapping_mul(10000));
        }
        if left <= 1 {
            return Ok(true);
        }
    }
}

/// The ±0x40 nudge of an axis toward b (0 on a zero axis).
fn nudge(d: i32) -> i32 {
    if d > 0 { 0x40 } else { (d >> 0x19) & -0x40 }
}

/// Three traversals: a → b, (a.x + ox, a.y) → (b.x, b.y − oy), (a.x, a.y + oy) → (b.x − ox, b.y).
fn three(c: &mut impl AstarCalls, a: (i32, i32), b: (i32, i32)) -> R<bool> {
    if !traversal(c, a, b)? {
        return Ok(false);
    }
    let (ox, oy) = (nudge(b.0.wrapping_sub(a.0)), nudge(b.1.wrapping_sub(a.1)));
    Ok(traversal(c, (a.0 + ox, a.1), (b.0, b.1 - oy))? && traversal(c, (a.0, a.1 + oy), (b.0 - ox, b.1))?)
}

/// Takes points in 1/512 tiles.
pub fn fine_los(c: &mut impl AstarCalls, a: (i32, i32), b: (i32, i32)) -> R<bool> {
    three(c, a, b)
}

/// One LOS3 line over subtiles a → b: |dx| + |dy| + 1 cells, err = |dx| − |dy|, err ≥ 1 steps x (ties step y).
fn line3(c: &mut impl AstarCalls, a: (i32, i32), b: (i32, i32)) -> R<bool> {
    let (sx, sy) = (dir(a.0, b.0), dir(a.1, b.1));
    let (adx, ady) = ((b.0 - a.0).abs(), (b.1 - a.1).abs());
    let (mut x, mut y, mut err, mut left) = (a.0, a.1, adx - ady, adx + ady + 1);
    loop {
        if !cell_open(c, x, y)? {
            return Ok(false);
        }
        if left - 1 == 0 || left < 1 {
            return Ok(true);
        }
        if err < 1 {
            err += 2 * adx;
            y += sy;
        } else {
            err -= 2 * ady;
            x += sx;
        }
        left -= 1;
    }
}

pub(super) fn straight_test(c: &mut impl AstarCalls, pf: &Pf, s: (i32, i32), g: (i32, i32), sf: (i32, i32), gf: (i32, i32)) -> R<bool> {
    if pf.fine {
        return three(c, (sf.0 + s.0 * 0x100, sf.1 + s.1 * 0x100), (gf.0 + g.0 * 0x100, gf.1 + g.1 * 0x100));
    }
    let o = |d: i32| if d > 0 { 1 } else { d >> 31 };
    let (ox, oy) = (o(g.0 - s.0), o(g.1 - s.1));
    Ok(line3(c, s, g)? && line3(c, (s.0 + ox, s.1), (g.0, g.1 - oy))? && line3(c, (s.0, s.1 + oy), (g.0 - ox, g.1))?)
}
