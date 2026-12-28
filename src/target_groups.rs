//! Target groups for the Eagle Artillery and the Grand Warden: candidates are weighed into a heat grid and the best
//! window, discounted by distance, forms the group. Gotcha: the game builds the kernel once and keeps it, while this
//! rebuilds it on each call.
use super::find_target::smart_healer_gate;
use super::group::{friendly_groups, group_target, weight};
use super::mem::{Mem, Ptr, R};
use super::object::{combat_getter, hitpoint_getter, hp_0_test, modifier_lookup, movement_getter};
use super::range::in_range;
use super::target_tests::{cloaked, disabled, layer_test, sees_cloaked};
use super::tick_calls::TickCalls;
use super::vt::{x, y};

const GRID_U: u32 = 0x6400;

/// Floored integer square root. A negative input gives 0.
fn isqrt(n: i32) -> i32 {
    (n.max(0) as u32).isqrt() as i32
}

/// A moving owner has no in-range gate and uses the smooth kernel.
pub fn moves(c: &mut impl TickCalls, owner: Ptr) -> R<bool> {
    let mov = movement_getter(c, owner)?;
    Ok(mov != 0 && c.i32(mov, 0xa0, "mov+0xa0 base speed")? > 0)
}

/// Group radius: an override for some units and friendly groups, else `TargetGroupsRadius`.
fn radius(c: &mut impl TickCalls, combat: Ptr, owner: Ptr) -> R<i32> {
    if c.u8(combat, 0x2a2, "combat+0x2a2")? == 0 && !friendly_groups(c, combat, owner)? {
        let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
        return c.i32(data, 0x1b8, "data+0x1b8 TargetGroupsRadius");
    }
    c.i32(combat, 0x324, "combat+0x324 group radius")
}

/// The member's weight if it passes the candidate filters.
fn candidate(c: &mut impl TickCalls, combat: Ptr, owner: Ptr, m: Ptr, friendly: bool) -> R<Option<i32>> {
    if m == owner || disabled(c, m)? {
        return Ok(None);
    }
    if cloaked(c, m)? && !friendly {
        let mods = modifier_lookup(c, owner)?;
        if mods == 0 || !sees_cloaked(c, mods)? {
            return Ok(None);
        }
    }
    if !hp_0_test(c, m)? || !layer_test(c, combat, m)? {
        return Ok(None);
    }
    if friendly {
        let mc = combat_getter(c, m)?;
        if mc != 0 && smart_healer_gate(c, mc)? {
            return Ok(None);
        }
    }
    if c.get_type(m)? == 1
        && (c.i32(m, 0x144, "char+0x144 spawn wait")? > 0 || c.i32(m, 0x148, "char+0x148 spawn wait")? > 0)
    {
        return Ok(None);
    }
    weight(c, combat, owner, m).map(Some)
}

/// Cell size, grid side n, window side k.
struct Grid {
    cell: i32,
    n: i32,
    k: i32,
}

fn grid(r: i32) -> Grid {
    let two_r = r.wrapping_shl(1);
    let cell = (two_r / 5).max(1);
    let n = GRID_U / cell as u32;
    let third = ((cell as u32 as u64 * 0x5555_5556) >> 32) as u32;
    let n = n + (GRID_U - n * cell as u32 > third) as u32;
    Grid { cell, n: n as i32, k: two_r / cell }
}

/// The weighting kernel. Its shape differs for moving and stationary owners.
fn kernel(g: &Grid, r: i32, moving: bool) -> Vec<i64> {
    let (cell, k) = (g.cell, g.k);
    let h = (cell as u32 >> 1) as i32;
    let half_span = (k as u32).wrapping_mul(cell as u32) >> 1;
    let off = |i: i32| -> i32 {
        if moving {
            return h.wrapping_sub(half_span as i32).wrapping_add(cell.wrapping_mul(i));
        }
        let d = (h as u64 + i as u64 * cell as u64) as i64 - half_span as i64;
        match d {
            0 => 0,
            d if d > 0 => (d as i32).wrapping_sub(h),
            d => h.wrapping_add(d as i32),
        }
    };
    let mut out = Vec::with_capacity((k.max(0) * k.max(0)) as usize);
    for a in 0..k {
        for b in 0..k {
            let (oa, ob) = (off(a), off(b));
            let d = isqrt(oa.wrapping_mul(oa).wrapping_add(ob.wrapping_mul(ob)));
            let v = r.wrapping_sub(d);
            let w = if moving {
                let div = cell & 0x7fff_fffe;
                let mut cl = v;
                if h <= v {
                    cl = h;
                }
                if v <= -h {
                    cl = -h;
                }
                if div == 0 { 0 } else { cl.wrapping_add(h).wrapping_mul(100) / div }
            } else if r == 0 {
                0
            } else {
                v.max(0).wrapping_mul(100) / r
            };
            out.push(w as i64);
        }
    }
    out
}

/// The best window origin, or None if no window reaches the minimum.
fn best_window(c: &mut impl TickCalls, owner: Ptr, g: &Grid, cells: &[i32], kern: &[i64], min: i64) -> R<Option<(i32, i32)>> {
    let (n, k, cell) = (g.n, g.k, g.cell);
    let span = cell.wrapping_mul(k);
    let neg_half = -(span / 2);
    let far = isqrt(0x4e20);
    let (mut best, mut at) = (0i64, (0, 0));
    for oy in 0..=n - k {
        for ox in 0..=n - k {
            let (mut score, mut total) = (0i64, 0i64);
            for row in 0..k {
                for col in 0..k {
                    let v = cells[((oy + row) * n + ox + col) as usize] as i64;
                    score += kern[(row * k + col) as usize] * v;
                    total += v;
                }
            }
            if total < min {
                continue;
            }
            if score.wrapping_mul(1000) > best {
                let dx = x(c, owner)?.wrapping_add(neg_half.wrapping_sub(cell.wrapping_mul(ox)));
                let dy = y(c, owner)?.wrapping_add(neg_half.wrapping_sub(cell.wrapping_mul(oy)));
                let d = isqrt(dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)));
                let f = far.wrapping_sub(d >> 8).wrapping_mul(1000) / far;
                let s = score.wrapping_mul((f.wrapping_mul(f) as u32 / 1000) as i64);
                score = if s > 1 { s } else { 1 };
            }
            if score > best {
                (best, at) = (score, (ox, oy));
            }
        }
    }
    Ok((best != 0).then_some(at))
}

/// Sets the candidate filter to enemies, or to the owner's team when `friendly`.
fn filter_team(c: &mut impl TickCalls, combat: Ptr, owner: Ptr, friendly: bool) -> R<()> {
    let hp = hitpoint_getter(c, owner)?;
    if hp == 0 {
        return c.set_i32(combat, 0x34c, -1, "+0x34c filter team");
    }
    c.write(combat + 0x354, 1, u64::from(!friendly), "+0x354 filter enemies")?;
    let team = c.i32(hp, 0x14, "hitpoint+0x14 team")?;
    c.set_i32(combat, 0x34c, team, "+0x34c filter team")
}

/// Returns true when a group was formed.
pub fn target_groups(c: &mut impl TickCalls, combat: Ptr, friendly: bool) -> R<bool> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let r = radius(c, combat, owner)?;
    let g = grid(r);
    c.set_i32(combat, 0x3cc, g.n.wrapping_mul(g.n), "+0x3cc grid count")?;
    c.set_i32(combat, 0x38c, 0, "+0x38c group count")?;
    // The group array is allocated by the caller, so only room for it is checked.
    if c.i32(combat, 0x388, "combat+0x388 group capacity")? < 0x14 {
        c.set_i32(combat, 0x388, 0x14, "+0x388 group capacity")?;
    }
    filter_team(c, combat, owner, friendly)?;
    let cands = c.group_candidates(combat, friendly)?;
    c.set_i32(combat, 0x3ac, cands.len() as i32, "+0x3ac candidates")?;
    if cands.is_empty() {
        return Ok(false);
    }
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let range = c.i32(data, 0x1bc, "data+0x1bc TargetGroupsRange")?;
    let moving = moves(c, owner)?;
    let mut cells = vec![0i32; (g.n * g.n) as usize];
    let mut peak = 0i32;
    for &m in &cands {
        let Some(w) = candidate(c, combat, owner, m, friendly)? else { continue };
        if !moving && !in_range(c, combat, m, 100)? {
            continue;
        }
        let (mx, my) = (x(c, m)?, y(c, m)?);
        if range != 0 {
            let (ox, oy) = (x(c, owner)?, y(c, owner)?);
            let (dx, dy) = (ox.wrapping_sub(mx), oy.wrapping_sub(my));
            let d2 = dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) as u32;
            if (mx | my) < 0 || d2 > range.wrapping_mul(range) as u32 {
                continue;
            }
        } else if (mx | my) < 0 {
            continue;
        }
        let (cx, cy) = (mx / g.cell, my / g.cell);
        if cx >= g.n || cy >= g.n {
            continue;
        }
        let i = (cx + cy * g.n) as usize;
        cells[i] = cells[i].wrapping_add(w);
        peak = peak.max(cells[i]);
    }
    if peak == 0 {
        return Ok(false);
    }
    if c.i32(combat, 0x3dc, "combat+0x3dc kernel count")? == 0 {
        c.set_i32(combat, 0x3dc, g.k.wrapping_mul(g.k), "+0x3dc kernel count")?;
    }
    if g.n < g.k {
        return Ok(false);
    }
    let min = c.i32(data, 0x1c0, "data+0x1c0 TargetGroupsMinWeight")?;
    let kern = kernel(&g, r, moving);
    let Some((ox, oy)) = best_window(c, owner, &g, &cells, &kern, min as i64)? else { return Ok(false) };
    let span = g.cell.wrapping_mul(g.k);
    let (x0, y0) = (ox.wrapping_mul(g.cell), oy.wrapping_mul(g.cell));
    let list = c.ptr(combat, 0x380, "combat+0x380 group members")?;
    let (mut n, mut sum) = (0i32, 0i32);
    for &m in &cands {
        let Some(w) = candidate(c, combat, owner, m, friendly)? else { continue };
        let (mx, my) = (x(c, m)?, y(c, m)?);
        if mx < x0 || mx > x0.wrapping_add(span) || my < y0 || my > y0.wrapping_add(span) {
            continue;
        }
        let near = moving || in_range(c, combat, m, 100)?;
        if w == 0 || !near {
            continue;
        }
        n = push_member(c, combat, list, m)?;
        sum = sum.wrapping_add(w);
    }
    if sum < min {
        c.set_i32(combat, 0x38c, 0, "+0x38c group count")?;
        return Ok(false);
    }
    group_target(c, combat)?;
    Ok(n != 0)
}

/// Appends a member and returns the new count. The array is never moved, so its owner must reserve room for it to grow.
pub fn push_member(c: &mut impl Mem, combat: Ptr, list: Ptr, m: Ptr) -> R<i32> {
    let n = c.i32(combat, 0x38c, "combat+0x38c group count")?;
    if n == c.i32(combat, 0x388, "combat+0x388 group capacity")? {
        let cap = if n.wrapping_mul(2) != 0 { n.wrapping_mul(2) } else { 5 };
        c.set_i32(combat, 0x388, cap, "+0x388 group capacity")?;
    }
    c.write(list + 8 * n as u64, 8, m, "group member")?;
    c.set_i32(combat, 0x38c, n.wrapping_add(1), "+0x38c group count")?;
    Ok(n.wrapping_add(1))
}

/// The Warden rebuilds its group when the refresh timer runs out.
pub fn warden_refresh(c: &mut impl TickCalls, combat: Ptr) -> R<bool> {
    if c.i32(combat, 0x328, "combat+0x328 Warden refresh")? != 0 {
        return Ok(false);
    }
    target_groups(c, combat, true)?;
    let t = c.global_i32(0x270)?;
    c.set_i32(combat, 0x328, t, "+0x328 Warden refresh")?;
    Ok(true)
}
