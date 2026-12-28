//! The smart healer's target choice: hurt allies are weighed into a coarse grid of 2×2-tile cells, the current target
//! is kept unless a cell beats it, and otherwise the ally with the best HealerWeight for its distance to that cell is
//! picked.
use super::gather_key::{len2, octile};
use super::mem::{Ptr, R};
use super::object::{combat_getter, hitpoint_getter, hp_0_test, movement_getter};
use super::step::{TARGET, active, is_siege};
use super::target_tests::layer_test;
use super::valid::ValidCalls;
use super::vt::{x, y};

const SIDE: u32 = 25;
const CELLS: usize = (SIDE * SIDE) as usize;
/// globals +0x6e8 CLONE_HEALER_WEIGHT_PERCENT.
const G_CLONE_WEIGHT: u64 = 0x6e8;
/// HealerWeight, falling back to level 1 HousingSpace when the column is blank.
pub const CDATA_HEALER_WEIGHT: u64 = 0xd8;

pub trait SmartHealerCalls: ValidCalls {
    /// The healer's team-mates, using the team filter set up for a healer.
    fn healer_candidates(&mut self, combat: Ptr) -> R<Vec<Ptr>>;
}

fn cell_of(c: &mut impl ValidCalls, obj: Ptr) -> R<i32> {
    let (cx, cy) = (x(c, obj)? >> 10, y(c, obj)? >> 10);
    Ok(if (cx as u32) < SIDE && (cy as u32) < SIDE { cx + cy * SIDE as i32 } else { -1 })
}

fn centre(cell: u32) -> (i32, i32) {
    (((cell % SIDE) << 10 | 0x200) as i32, ((cell / SIDE) << 10 | 0x200) as i32)
}

/// Distance past the attack range in tiles, d + d²/4.
fn penalty(dist: i32, range: i32) -> i32 {
    let d = (dist.wrapping_sub(range).max(0) as u32) >> 9;
    d.wrapping_add(d.wrapping_mul(d) >> 2) as i32
}

/// The cell's hurt weight plus a quarter of each edge neighbour's, halved and capped at 20.
fn cell_score(g: &[u32; CELLS], cell: u32) -> i32 {
    let (col, row) = (cell % SIDE, cell / SIDE);
    let mut s = g[cell as usize] & 0xffff;
    for (cx, cy) in [(col, row.wrapping_sub(1)), (col, row + 1), (col.wrapping_sub(1), row), (col + 1, row)] {
        if cx < SIDE && cy < SIDE {
            s += g[(cx + cy * SIDE) as usize] >> 2 & 0x3fff;
        }
    }
    (s >> 1).min(20) as i32
}

/// HealerWeight, scaled by CLONE_HEALER_WEIGHT_PERCENT for a lifetime character (+0x18f: clones, Mirror copies).
fn weight(c: &mut impl ValidCalls, cand: Ptr) -> R<(i32, bool)> {
    let def = c.ptr(cand, 0x18, "char+0x18 data")?;
    let w = c.def_word(def, CDATA_HEALER_WEIGHT, "CharacterData+0xd8 HealerWeight")? as i32;
    if c.u8(cand, 0x18f, "char+0x18f lifetime")? == 0 {
        return Ok((w, false));
    }
    Ok((w.wrapping_mul(c.global_i32(G_CLONE_WEIGHT)?) / 100, true))
}

fn hurt(c: &mut impl ValidCalls, hp: Ptr) -> R<bool> {
    Ok(c.i32(hp, 0x20, "hitpoint+0x20 hp")? != c.i32(hp, 0x1c, "hitpoint+0x1c max hp")?
        || c.i32(hp, 0x2c, "hitpoint+0x2c ticks since hit")? < 0x1e)
}

/// Returns the hitpoint component (possibly 0) of a candidate that passes. Only the first of the two candidate loops
/// skips the healer's own kind.
fn eligible(c: &mut impl ValidCalls, combat: Ptr, cand: Ptr, own_kind: Option<Ptr>) -> R<Option<Ptr>> {
    let hp = hitpoint_getter(c, cand)?;
    if c.get_type(cand)? != 1 || !hp_0_test(c, cand)? {
        return Ok(None);
    }
    if (hp != 0 && c.i32(hp, 0x98, "hitpoint+0x98 extra life")? > 0) || is_siege(c, cand)? {
        return Ok(None);
    }
    let reached = match own_kind {
        Some(d) => c.ptr(cand, 0x18, "char+0x18 data")? != d && active(c, cand)? && layer_test(c, combat, cand)?,
        None => layer_test(c, combat, cand)? && active(c, cand)?,
    };
    if !reached {
        return Ok(None);
    }
    let cc = combat_getter(c, cand)?;
    if cc != 0 && (c.ptr(cc, 0x498, "combat+0x498 master")? != 0 || c.damage_0(cc)? < 0) {
        return Ok(None);
    }
    let mov = movement_getter(c, cand)?;
    if mov != 0 && c.i32(mov, 0xa0, "mov+0xa0 base speed")? < 1 {
        return Ok(None);
    }
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    if hp != 0
        && c.u8(data, 0x25d, "data+0x25d OnlyHealDamagedTargets")? != 0
        && c.i32(hp, 0x20, "hitpoint+0x20 hp")? == c.i32(hp, 0x1c, "hitpoint+0x1c max hp")?
    {
        return Ok(None);
    }
    Ok(Some(hp))
}

/// Returns the ally to heal, or 0, and stores the candidate count and aim point.
pub fn smart_healer(c: &mut impl SmartHealerCalls, combat: Ptr) -> R<Ptr> {
    let mut grid = [0u32; CELLS];
    c.set_i32(combat, 0x22c, 0, "combat+0x22c candidates")?;
    let cands = c.healer_candidates(combat)?;
    c.set_i32(combat, 0x22c, cands.len() as i32, "combat+0x22c candidates")?;
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let own_kind = c.ptr(owner, 0x18, "obj+0x18 data")?;
    // Weight goes in the high half, and also in the low half when hurt.
    for &cand in &cands {
        let Some(hp) = eligible(c, combat, cand, Some(own_kind))? else { continue };
        let cell = cell_of(c, cand)?;
        if cell < 0 {
            continue;
        }
        let (w, clone) = weight(c, cand)?;
        let w = (if clone && w < 2 { 1 } else { w }) / 2 + 1;
        let mut v = grid[cell as usize].wrapping_add((w as u32) << 16);
        if hp != 0 && hurt(c, hp)? {
            v = v.wrapping_add(w as u32);
        }
        grid[cell as usize] = v;
    }
    // The current target's cell sets the bar.
    let mut cur = c.ptr(combat, TARGET, "combat+0x28 target")?;
    if cur != 0 && !active(c, cur)? {
        cur = 0;
    }
    let cur_cell = if cur != 0 { cell_of(c, cur)? } else { -1 };
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let range = c.i32(data, 0xc, "data+0xc AttackRange")?;
    let (ox, oy) = (x(c, owner)?, y(c, owner)?);
    let pen = |cell: u32| {
        let (cx, cy) = centre(cell);
        penalty(octile(cx.wrapping_sub(ox), cy.wrapping_sub(oy)), range)
    };
    let base = if cur_cell < 0 {
        penalty(octile(-0x1c00, 0x200), range).wrapping_neg()
    } else {
        cell_score(&grid, cur_cell as u32).wrapping_sub(pen(cur_cell as u32))
    };
    // A cell must beat the bar by about half. The fallback is the cell with the most weight.
    let mut bar = base.wrapping_add(if base < 1 { 1 } else { (base as u32 >> 1) as i32 + 1 });
    let mut most = penalty(octile(-0x6200, 0x200), range).wrapping_neg();
    let (mut best_cell, mut most_cell) = (-1i32, -1i32);
    let siege_owner = is_siege(c, owner)?;
    for cell in 0..CELLS as u32 {
        let p = pen(cell);
        let s = cell_score(&grid, cell);
        if s > 0 && s.wrapping_sub(p) > bar {
            bar = s.wrapping_sub(p);
            best_cell = cell as i32;
        }
        let h = (grid[cell as usize] >> 16) as i16 as i32;
        if (h > 1 || (h == 1 && siege_owner)) && h.min(20).wrapping_sub(p) > most {
            most = h.min(20).wrapping_sub(p);
            most_cell = cell as i32;
        }
    }
    if best_cell < 0 {
        if cur != 0 {
            return Ok(cur);
        }
        best_cell = most_cell;
        if best_cell < 0 {
            return Ok(0);
        }
    }
    // HealerWeight over distance to the cell. A full-HP ally not hit lately counts a quarter, and ties go to the one
    // nearer the centre.
    let (px, py) = centre(best_cell as u32);
    let (mut pick, mut pick_v, mut pick_d2) = (0, 0i32, i32::MAX);
    for &cand in &cands {
        let Some(hp) = eligible(c, combat, cand, None)? else { continue };
        if hp == 0 {
            continue;
        }
        let (w, _) = weight(c, cand)?;
        if w == 0 {
            continue;
        }
        let cell = cell_of(c, cand)?;
        let v = if cell < 0 {
            1
        } else {
            let cell = cell as u32;
            let side = |d: i32| {
                let t = d.wrapping_add(0x200);
                if t >= 0 { t } else { (-0x200i32).wrapping_sub(d) }
            };
            let a = side((((cell % SIDE) << 10) as i32).wrapping_sub(px));
            let b = side((((cell / SIDE) << 10) as i32).wrapping_sub(py));
            let sum = a.wrapping_add(b);
            let mut v = if sum == 0 { w } else { w.checked_div(sum.wrapping_mul(4)).unwrap_or(0) };
            if c.i32(hp, 0x20, "hitpoint+0x20 hp")? == c.i32(hp, 0x1c, "hitpoint+0x1c max hp")?
                && c.i32(hp, 0x2c, "hitpoint+0x2c ticks since hit")? >= 0x1e
            {
                v >>= 2;
            }
            if (v as u32) < 2 { 1 } else { v }
        };
        if v < pick_v {
            continue;
        }
        let ax = px.wrapping_sub(x(c, cand)?);
        c.set_i32(combat, 0xa8, ax, "combat+0xa8 aim x")?;
        let ay = py.wrapping_sub(y(c, cand)?);
        c.set_i32(combat, 0xac, ay, "combat+0xac aim y")?;
        let d2 = len2(ax, ay);
        if v > pick_v || d2 < pick_d2 {
            (pick, pick_v, pick_d2) = (cand, v, d2);
        }
    }
    Ok(pick)
}
