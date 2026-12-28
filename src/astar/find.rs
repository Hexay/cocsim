//! Path search: goal snapping, a straight shortcut, tile A* and a finer pass over subtiles.
use super::heap::search;
use super::los::straight_test;
use super::tile::{passable, sub_open_cost, subtile_cost, tile_at};
use super::{AstarCalls, INF, Pf, isqrt};
use crate::mem::{R, missing};

/// The cost below which a subtile is walkable: INF when walls are priced (+0x10), else 1.
fn threshold(pf: &Pf) -> i32 {
    if pf.priced { INF } else { 1 }
}

/// Goal snap: the first strict-nearest (d²) walkable subtile in the box goal ± isqrt(|goal − start|²), clamped to
/// [0, 2W) × [0, 2H), x outer; None when the box is empty or holds none.
fn snap(c: &mut impl AstarCalls, pf: &Pf, s: (i32, i32), g: (i32, i32)) -> R<Option<(i32, i32)>> {
    let (dx, dy) = (g.0.wrapping_sub(s.0), g.1.wrapping_sub(s.1));
    let r = isqrt(dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)));
    let clamp = |v: i32, n: i32| if v > 0 { v.min(2 * n) } else { 0 };
    let (lx, ly) = (clamp(g.0 - r, pf.w), clamp(g.1 - r, pf.h));
    let (hx, hy) = (clamp(g.0 + r, pf.w), clamp(g.1 + r, pf.h));
    if !(hx > lx && hy > ly) {
        return Ok(None);
    }
    let (mut best, mut at) = (INF, None);
    for x in lx..hx {
        for y in ly..hy {
            if subtile_cost(c, x, y)? < threshold(pf) {
                let d2 = (x - g.0).wrapping_mul(x - g.0).wrapping_add((y - g.1).wrapping_mul(y - g.1));
                if d2 < best {
                    (best, at) = (d2, Some((x, y)));
                }
            }
        }
    }
    Ok(at)
}

/// The tile path is goal first and empty when there is none. `g` is snapped in place.
pub(super) fn find_path(c: &mut impl AstarCalls, pf: &mut Pf, s: (i32, i32), g: &mut (i32, i32), sf: (i32, i32), gf: (i32, i32),
                        snap_goal: bool) -> R<()> {
    pf.straight = false;
    pf.list.clear();
    if !passable(c, s.0, s.1)? {
        return Ok(());
    }
    if subtile_cost(c, g.0, g.1)? >= threshold(pf) {
        if !snap_goal {
            return Ok(());
        }
        match snap(c, pf, s, *g)? {
            Some(p) => *g = p,
            None => return Ok(()),
        }
    }
    let s_tile = (s.1 >> 1) * pf.w + (s.0 >> 1);
    let g_tile = (g.1 >> 1) * pf.w + (g.0 >> 1);
    let direct = s_tile == g_tile && subtile_cost(c, s.0, s.1)? < threshold(pf);
    if direct || straight_test(c, pf, s, *g, sf, gf)? {
        pf.list = vec![g_tile, s_tile];
        pf.straight = true;
        return Ok(());
    }
    search(c, pf, s_tile, g_tile)?;
    if !pf.list.is_empty() {
        pf.list.push(s_tile);
    }
    corridor(c, pf, s)
}

/// Dijkstra over the walkable subtiles of the path tiles. Ties go to the first minimum and duplicates are allowed.
fn corridor(c: &mut impl AstarCalls, pf: &mut Pf, s: (i32, i32)) -> R<()> {
    let (mw, mh) = c.map_size()?;
    let w2 = mw * 2;
    let total = mh * w2 * 2;
    pf.parent.fill(-1);
    pf.key.fill(-1);
    let start = s.0 + s.1 * w2;
    let mut marked = 0;
    for k in 0..pf.list.len() {
        let idx = pf.list[k];
        let ty = if pf.w != 0 { idx / pf.w } else { 0 };
        let tx = idx - ty * pf.w;
        let Some(t) = tile_at(c, tx, ty)? else { return missing("corridor tile off the map") };
        let u = mw * 4 * ty + tx * 2;
        let whole = match pf.mode {
            0x11 => false,
            0x10 => t.flags >> 2 & 1 != 0,
            _ => t.flags & 1 != 0 && t.flags >> 2 & 1 != 0,
        };
        for (i, j, off) in [(0, 0, 0), (1, 0, 1), (0, 1, w2), (1, 1, w2 + 1)] {
            if whole || sub_open_cost(t, i, j) != INF {
                pf.key[(u + off) as usize] = INF;
                marked += 1;
            }
        }
    }
    pf.heap = vec![start];
    pf.key[start as usize] = 1;
    let mut pops = 0;
    while pops < marked && !pf.heap.is_empty() {
        let n = pf.heap.len();
        let (mut best, mut at) = (INF, 0);
        for (j, &e) in pf.heap.iter().enumerate() {
            if pf.key[e as usize] < best {
                (best, at) = (pf.key[e as usize], j);
            }
        }
        // no entry below INF: the client takes the last entry's node but removes index 0
        let cur = if best == INF { pf.heap[n - 1] } else { pf.heap[at] };
        let d = pf.key[cur as usize];
        pf.heap.remove(at);
        if n <= 0x1000 {
            let (nn, ss) = (cur - w2, cur + w2);
            let near = [(nn, 0 <= nn && nn < total, 100), (ss, 0 <= ss && ss < total, 100),
                        (cur - 1, 0 < cur && cur <= total, 100), (cur + 1, cur > -2 && cur + 1 < total, 100),
                        (nn - 1, 0 < nn && nn <= total, 0x8d), (nn + 1, nn > -2 && nn + 1 < total, 0x8d),
                        (ss - 1, 0 < ss && ss <= total, 0x8d), (ss + 1, ss > -2 && ss + 1 < total, 0x8d)];
            for (j, inside, step) in near {
                let nd = d.wrapping_add(step);
                if inside && nd < pf.key[j as usize] {
                    pf.key[j as usize] = nd;
                    pf.parent[j as usize] = cur;
                    pf.heap.push(j);
                }
            }
        }
        pops += 1;
    }
    Ok(())
}
