//! Tile A* and its heap. Keys accumulate every step's heuristic, and an open tile's key drops without the heap being
//! re-sifted.
use super::tile::{sub_open_cost, tile_at, tile_cost};
use super::{AstarCalls, INF, Pf};
use crate::mem::R;

fn sift_up(pf: &mut Pf, tile: i32) {
    pf.heap.push(tile);
    let mut i = pf.heap.len() - 1;
    while i > 0 {
        let p = (i - 1) >> 1;
        let (a, b) = (pf.heap[i], pf.heap[p]);
        if pf.key[b as usize] <= pf.key[a as usize] {
            return;
        }
        pf.heap.swap(i, p);
        i = p;
    }
}

/// The right child is checked first and ties stay put.
fn pop(pf: &mut Pf) -> i32 {
    let top = pf.heap[0];
    let last = pf.heap.pop().unwrap_or(top);
    if pf.heap.is_empty() {
        return top;
    }
    pf.heap[0] = last;
    let (n, k) = (pf.heap.len(), |pf: &Pf, j: usize| pf.key[pf.heap[j] as usize]);
    let mut i = 0;
    loop {
        let (l, r) = (2 * i + 1, 2 * i + 2);
        let mut best = i;
        if r < n && k(pf, i) > k(pf, r) {
            best = r;
        }
        if l < n && k(pf, best) > k(pf, l) {
            best = l;
        }
        if best == i {
            return top;
        }
        pf.heap.swap(i, best);
        i = best;
    }
}

/// Prices a neighbour and opens it or lowers its cost.
fn relax(c: &mut impl AstarCalls, pf: &mut Pf, from: i32, x: i32, y: i32, idx: i32, mut step: i32) -> R<()> {
    if y < 0 || x < 0 || pf.h <= y || pf.w <= x || pf.state[idx as usize] == 2 {
        return Ok(());
    }
    let cost = tile_cost(c, x, y)?;
    let gated = pf.mode & !1 == 0x12;
    let thr = if gated || !pf.priced { 1 } else { INF };
    let price = if cost < thr {
        pf.mode.wrapping_mul(cost) >> 8
    } else {
        let Some(t) = tile_at(c, x, y)? else { return Ok(()) };
        if gated {
            if !c.gate_open(x, y)? && (pf.mode != 0x13 || t.flags & 1 == 0) {
                return Ok(());
            }
        } else if t.flags >> 2 & 1 == 0 || (pf.mode != 0x10 && t.flags & 1 == 0) {
            return Ok(());
        }
        0x100
    };
    if let Some(pct) = c.step_pct(x, y)?.filter(|&p| p != 100) {
        step = pct.wrapping_mul(step) / 100;
    }
    let h = (pf.goal.0 - x).wrapping_abs() + (pf.goal.1 - y).wrapping_abs();
    let k = step.wrapping_add(price).wrapping_add(pf.key[from as usize]).wrapping_add(h.wrapping_mul(10));
    let i = idx as usize;
    match pf.state[i] {
        1 if k < pf.key[i] => (pf.key[i], pf.parent[i]) = (k, from),
        0 => {
            pf.state[i] = 1;
            pf.list.push(idx);
            (pf.parent[i], pf.key[i]) = (from, k);
            sift_up(pf, idx);
        }
        _ => {}
    }
    Ok(())
}

/// A straight step needs an open subtile on that side and a diagonal one an open corner. A wall tile is open on every
/// side.
fn expand(c: &mut impl AstarCalls, pf: &mut Pf, idx: i32) -> R<()> {
    let w = pf.w;
    let y = if w != 0 { idx / w } else { 0 };
    let x = idx - y * w;
    let Some(t) = tile_at(c, x, y)? else { return Ok(()) };
    let [o00, o10, o01, o11] = if t.flags >> 2 & 1 != 0 {
        [true; 4]
    } else {
        [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(i, j)| sub_open_cost(t, i, j) != INF)
    };
    let moves = [(o00 || o10, 0, -1, -w, 100), (o11 || o01, 0, 1, w, 100), (o00 || o01, -1, 0, -1, 100),
                 (o11 || o10, 1, 0, 1, 100), (o00, -1, -1, -w - 1, 0x8d), (o01, -1, 1, w - 1, 0x8d),
                 (o10, 1, -1, 1 - w, 0x8d), (o11, 1, 1, w + 1, 0x8d)];
    for (open, dx, dy, di, step) in moves {
        if open {
            relax(c, pf, idx, x + dx, y + dy, idx + di, step)?;
        }
    }
    Ok(())
}

/// The path is left goal first without the start, and is empty when the goal is not reached.
pub(super) fn search(c: &mut impl AstarCalls, pf: &mut Pf, start: i32, goal: i32) -> R<()> {
    let key = (start, goal, pf.mode);
    if let Some(tiles) = c.kept_path(key)? {
        pf.list = tiles.to_vec();
        return Ok(());
    }
    pf.heap.clear();
    let gy = if pf.w != 0 { goal / pf.w } else { 0 };
    pf.goal = (goal - gy * pf.w, gy);
    pf.state.fill(0);
    pf.key.fill(0);
    pf.list = vec![start];
    pf.parent[start as usize] = -1;
    pf.parent[goal as usize] = -1;
    expand(c, pf, start)?;
    // the client moves the last opened tile into slot 0 (the list is rebuilt below)
    let n = pf.list.len() - 1;
    pf.list[0] = pf.list[n];
    pf.list.truncate(n);
    pf.state[start as usize] = 2;
    if pf.heap.is_empty() || pf.list.is_empty() {
        return Ok(());
    }
    loop {
        let top = pop(pf);
        pf.state[top as usize] = 2;
        expand(c, pf, top)?;
        if pf.state[goal as usize] == 2 || pf.heap.is_empty() {
            break;
        }
    }
    pf.list.clear();
    if goal != -1 {
        let (mut at, mut p) = (goal, pf.parent[goal as usize]);
        while p != -1 {
            pf.list.push(at);
            at = p;
            p = pf.parent[p as usize];
        }
    }
    c.keep_path(key, &pf.list);
    Ok(())
}
