//! Tile-map record readers (`map` = the owner's tile map, `t` = a 0x20-byte tile record).
use super::{AstarCalls, INF, Tile};
use crate::mem::R;

pub(super) fn tile_at(c: &mut impl AstarCalls, x: i32, y: i32) -> R<Option<Tile>> {
    let (w, h) = c.map_size()?;
    if w <= x || (x | y) < 0 || y >= h {
        return Ok(None);
    }
    c.tile(x, y).map(Some)
}

/// Splits a subtile coordinate into tile and remainder, truncating toward zero.
fn split(v: i32) -> (i32, i32) {
    let half = (if v < 0 { v + 1 } else { v }) >> 1;
    (half, v - 2 * half)
}

/// The record of the tile holding subtile (sx, sy): (tile, i, j), None off the map. Subtile −1 maps to tile 0 with
/// index −1 (the C division), which the leaves then treat as out of the tile.
fn subtile_tile(c: &mut impl AstarCalls, sx: i32, sy: i32) -> R<Option<(Tile, i32, i32)>> {
    let ((tx, i), (ty, j)) = (split(sx), split(sy));
    let (w, h) = c.map_size()?;
    if tx < w && ((if sx < 0 { sx + 1 } else { sx }) | (if sy < 0 { sy + 1 } else { sy })) >> 1 >= 0 && ty < h {
        return Ok(Some((c.tile(tx, ty)?, i, j)));
    }
    Ok(None)
}

/// The tile's cost if positive, else infinite for a blocked subtile and 0 for an open one.
pub(super) fn sub_open_cost(t: Tile, i: i32, j: i32) -> i32 {
    if t.cost < 1 {
        return if (t.mask as i8 as i32) >> ((i + 2 * j) & 0x1f) & 1 != 0 { INF } else { 0 };
    }
    t.cost
}

/// Like `sub_open_cost`, but an index outside 0..2 is infinite.
fn sub_cost(t: Tile, i: i32, j: i32) -> i32 {
    if t.cost > 0 {
        return t.cost;
    }
    if (i as u32 | j as u32) > 1 {
        return INF;
    }
    if 1 << ((i + 2 * j) & 0x1f) & (t.mask as i8 as i32) != 0 { INF } else { 0 }
}

pub fn subtile_cost(c: &mut impl AstarCalls, sx: i32, sy: i32) -> R<i32> {
    Ok(match subtile_tile(c, sx, sy)? {
        Some((t, i, j)) => sub_cost(t, i, j),
        None => INF,
    })
}

/// Off the map is not passable.
pub fn passable(c: &mut impl AstarCalls, sx: i32, sy: i32) -> R<bool> {
    Ok(match subtile_tile(c, sx, sy)? {
        Some((t, i, j)) => (i as u32 | j as u32) < 2 && (t.mask as i8 as i32) >> ((i + 2 * j) & 0x1f) & 1 == 0,
        None => false,
    })
}

/// The tile's cost if positive. Otherwise infinite when all four subtiles are blocked or off the map, else 0.
pub(super) fn tile_cost(c: &mut impl AstarCalls, x: i32, y: i32) -> R<i32> {
    let (w, h) = c.map_size()?;
    if !(x < w && (x | y) >= 0 && y < h) {
        return Ok(INF);
    }
    let t = c.tile(x, y)?;
    let open = (t.mask ^ 0xff) & 0xf != 0;
    Ok(if t.cost < 1 { if open { 0 } else { INF } } else { t.cost })
}

pub(super) fn sub_clear(t: Tile, k: i32) -> bool {
    (t.mask as i8 as i32) >> (k & 0x1f) & 1 == 0
}
