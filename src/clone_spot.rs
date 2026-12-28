//! Where the Clone spell puts a ground unit's copy: the spot itself on a free tile, otherwise an open corner there or
//! on a neighbouring tile.
use super::astar::AstarCalls;
use super::mem::{Ptr, R};
use super::object::hp_0_test;

/// The tiles tried after the spot's own, in client order.
const NEAR: [(i32, i32); 8] = [(1, 0), (-1, 1), (0, 1), (1, 1), (-1, -1), (0, -1), (1, -1), (-1, 0)];

/// `mask` marks the blocked subtiles.
#[derive(Clone, Copy, Debug)]
pub struct SpotTile {
    pub free: bool,
    pub mask: u8,
}

/// The level's size +0x18 / +0x1c and whether a border tile is out of play (+0x244).
#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    pub w: i32,
    pub h: i32,
    pub border: bool,
}

/// A coordinate up to `slack` outside the map snaps to its edge. Further out gives None.
fn clamp(v: i32, size: i32, border: bool, slack: i32) -> Option<i32> {
    let mut v = if v <= -slack || v >= 0 { v } else { 0 };
    let mut edge = size;
    if border {
        edge -= 0x200;
        v = if v > 0 { v } else { 0x200 };
        if edge < v - slack {
            return None;
        }
    }
    Some(if edge + slack <= v || v <= edge { v } else { edge })
}

/// `tile` returns None off the map.
pub fn spot_search(b: Bounds, (x, y): (i32, i32), mut tile: impl FnMut(i32, i32) -> R<Option<SpotTile>>)
                   -> R<Option<(i32, i32)>> {
    const SLACK: i32 = 10 * 0x200;
    let (Some(x), Some(y)) = (clamp(x, b.w, b.border, SLACK), clamp(y, b.h, b.border, SLACK)) else { return Ok(None) };
    let (tx, ty) = (x / 0x200, y / 0x200);
    for (i, (dx, dy)) in std::iter::once((0, 0)).chain(NEAR).enumerate() {
        let Some(t) = tile(tx + dx, ty + dy)? else { continue };
        let origin = ((tx + dx) << 9, (ty + dy) << 9);
        if t.free {
            return Ok(Some(if i == 0 { (x, y) } else { origin }));
        }
        if let Some(k) = (0..4).find(|k| t.mask >> k & 1 == 0) {
            return Ok(Some((origin.0 | (k & 1) << 8, origin.1 | (k >> 1) << 8)));
        }
    }
    Ok(None)
}

/// A tile is free when none of its objects is still standing.
pub fn level_spot(c: &mut impl AstarCalls, level: Ptr, at: (i32, i32)) -> R<Option<(i32, i32)>> {
    let b = Bounds {
        w: c.i32(level, 0x18, "level+0x18 map w")?,
        h: c.i32(level, 0x1c, "level+0x1c map h")?,
        border: c.u8(level, 0x244, "level+0x244 border")? != 0,
    };
    let (w, h) = c.map_size()?;
    spot_search(b, at, |tx, ty| {
        if tx < 0 || ty < 0 || tx >= w || ty >= h {
            return Ok(None);
        }
        let mut free = true;
        for o in c.tile_objects(tx, ty)? {
            free &= !hp_0_test(c, o)?;
        }
        Ok(Some(SpotTile { free, mask: c.tile(tx, ty)?.mask }))
    })
}
