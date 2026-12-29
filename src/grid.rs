//! The battle grid: finds objects within a radius in the game's order, which decides who an area hit kills first.
use super::area_hit::AreaCalls;
use super::mem::{Ptr, R};
use super::vt::{height, width, x, y};
use std::collections::BTreeMap;

const CELL: i32 = 0x800;
/// Cells per side of the level.
const SIDE: i32 = 25;
const WIDE: i32 = 0x2800;

/// What changed in the character lists since the grid was sorted.
#[derive(Default)]
pub struct Since {
    /// grid +0xf0: the 2a character pass runs, gathers scan the list
    pub stale: bool,
    /// removed by 3a, in list order: (gid, position)
    pub gone: Vec<(i32, (i32, i32))>,
    /// added (grid +0x40, walked last)
    pub born: Vec<Ptr>,
}

fn near((px, py): (i32, i32), (ax, ay): (i32, i32), r: i32) -> bool {
    let (dx, dy) = (px.wrapping_sub(ax) as u32, py.wrapping_sub(ay) as u32);
    dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) < (r as u32).wrapping_mul(r as u32)
}

fn char_cell((px, py): (i32, i32)) -> i32 {
    let c = |v: i32| (v.max(0) / CELL).min(SIDE - 1);
    c(py) * SIDE + c(px)
}

/// Measures to the footprint's nearest point when `boxed`, else to the centre. The radius is strict.
pub fn buildings(c: &mut impl AreaCalls, at: (i32, i32), r: i32, boxed: bool) -> R<Vec<Ptr>> {
    if r < 1 {
        return Ok(Vec::new());
    }
    let mut out: Vec<(i32, Ptr)> = Vec::new();
    for obj in c.area_objects(false)? {
        if c.get_type(obj)? != 0 {
            continue;
        }
        let p = if boxed {
            let (px, py) = (c.i32(obj, 0x20, "obj+0x20 x")?, c.i32(obj, 0x24, "obj+0x24 y")?);
            let (w, h) = (width(c, obj)?.wrapping_mul(0x200), height(c, obj)?.wrapping_mul(0x200));
            (at.0.min(px.wrapping_add(w - 1)).max(px), at.1.min(py.wrapping_add(h - 1)).max(py))
        } else {
            (x(c, obj)?, y(c, obj)?)
        };
        if near(p, at, r) {
            out.push((p.1 / CELL * SIDE + p.0 / CELL, obj));
        }
    }
    if r <= WIDE {
        out.sort_by_key(|e| e.0);
    }
    Ok(out.into_iter().map(|e| e.1).collect())
}

pub fn characters(c: &mut impl AreaCalls, at: (i32, i32), r: i32) -> R<Vec<Ptr>> {
    if r < 1 {
        return Ok(Vec::new());
    }
    let mut list = Vec::new();
    for obj in c.area_objects(true)? {
        let p = (c.i32(obj, 0x20, "obj+0x20 x")?, c.i32(obj, 0x24, "obj+0x24 y")?);
        list.push((c.i32(obj, 0x30, "obj+0x30 gid")?, obj, p));
    }
    if !list.iter().any(|e| near(e.2, at, r)) {
        return Ok(Vec::new());
    }
    let since = c.grid_since()?;
    if r <= WIDE && !since.stale {
        list = sorted(list, &since);
    }
    let mut out = Vec::new();
    for (_, obj, p) in list {
        if near(p, at, r) && (c.u8(obj, 0x194, "char+0x194 burrowed")? == 0 || c.u8(obj, 0x195, "char+0x195")? != 0) {
            out.push(obj);
        }
    }
    Ok(out)
}

/// A character of the list: gid, address, position.
pub type Placed = (i32, Ptr, (i32, i32));

/// Removing an entry moves the cell's last entry into the freed slot.
pub fn sorted(list: Vec<Placed>, since: &Since) -> Vec<Placed> {
    let mut cells: BTreeMap<i32, Vec<Placed>> = BTreeMap::new();
    let (extra, mut list): (Vec<_>, Vec<_>) = list.into_iter().partition(|e| since.born.contains(&e.1));
    list.extend(since.gone.iter().map(|&(gid, at)| (gid, 0, at)));
    list.sort_by_key(|e| e.0);
    for e in list {
        cells.entry(char_cell(e.2)).or_default().push(e);
    }
    for &(gid, at) in &since.gone {
        let v = cells.entry(char_cell(at)).or_default();
        if let Some(i) = v.iter().position(|e| e.0 == gid) {
            v.swap_remove(i);
        }
    }
    cells.into_values().flatten().chain(extra).collect()
}

/// Buildings come before characters. `chars_only` skips the buildings.
pub fn gather(c: &mut impl AreaCalls, at: (i32, i32), r: i32, chars_only: bool, boxed: bool) -> R<Vec<Ptr>> {
    let mut out = if chars_only { Vec::new() } else { buildings(c, at, r, boxed)? };
    out.extend(characters(c, at, r)?);
    Ok(out)
}
