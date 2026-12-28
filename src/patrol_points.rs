//! Patrol waypoints around a defending hero's building: four inner corners when the building is wider than the patrol
//! radius, else eight points on a circle pulled inward to open ground.
use super::mem::{Mem, Ptr, R};
use super::mover::length;
use super::object::hp_0_test;
use super::target_tests::is_wall;
use super::vt::{height, inset, width, x, y};
use crate::client_trig::sin1024;

fn sine(d: u32) -> i32 {
    sin1024(d) as i32
}

/// The home object's footprint: +0x20 / +0x24 (client units), vt+0x88 / +0x90 (tiles); vt+0x38 / +0x40 is its centre.
#[derive(Clone, Copy, Debug)]
pub struct Footprint {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// True when the subtile is on the map and no building footprint covers it. `live` counts only buildings still
/// standing.
pub fn footprint_free(m: &mut impl Mem, blds: &[Ptr], sx: i32, sy: i32, live: bool) -> R<bool> {
    let n = 2 * crate::geom::MAP_TILES;
    if !(0..n).contains(&sx) || !(0..n).contains(&sy) {
        return Ok(false);
    }
    for &b in blds {
        let (Ok(x0), Ok(y0)) = (m.i32(b, 0x20, "obj+0x20 x"), m.i32(b, 0x24, "obj+0x24 y")) else { continue };
        let (w, h) = (width(m, b)?, height(m, b)?);
        let k = if is_wall(m, b)? { 0 } else { inset(m, b)? * 256 };
        let (ix, iy) = (sx * 256 - x0, sy * 256 - y0);
        let inside = |i: i32, n: i32| i >= k && i + 256 <= n * 512 - k;
        if inside(ix, w) && inside(iy, h) && (!live || hp_0_test(m, b)?) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// A building's footprint.
pub fn footprint(c: &mut impl Mem, b: Ptr) -> R<Footprint> {
    let (cx, cy, w, h) = (x(c, b)?, y(c, b)?, width(c, b)?, height(c, b)?);
    Ok(Footprint { x: cx.wrapping_sub(w << 8), y: cy.wrapping_sub(h << 8), w, h })
}

/// `radius` is in the game's distance units and `passable(sx, sy)` reads the map as it stood at load.
pub fn patrol_points(passable: &mut impl FnMut(i32, i32) -> R<bool>, radius: i32, f: Footprint)
                     -> R<Vec<(i32, i32)>> {
    if radius == 0 {
        return Ok(Vec::new());
    }
    let (w, h) = (f.w, f.h);
    let (ws, hs) = (w.wrapping_mul(0x100), h.wrapping_mul(0x100));
    if (radius.wrapping_mul(radius) as u32) < (ws.wrapping_mul(ws).wrapping_add(hs.wrapping_mul(hs)) as u32) {
        let (hi_x, lo_x) = (f.x.wrapping_add(w * 0x200) - 0x80, f.x + 0x80);
        let (hi_y, lo_y) = (f.y.wrapping_add(h * 0x200) - 0x80, f.y + 0x80);
        return Ok(vec![(hi_x, hi_y), (lo_x, hi_y), (lo_x, lo_y), (hi_x, lo_y)]);
    }
    let (cx, cy) = (f.x.wrapping_add(w << 8), f.y.wrapping_add(h << 8));
    let mut out = Vec::with_capacity(8);
    for i in 0..8u32 {
        let a = (i * 0x2d0 + 0x168) >> 4;
        let dx = sine(a + 0x5a).wrapping_mul(radius) / 1024;
        let dy = sine(a).wrapping_mul(radius) / 1024;
        let (mut px, mut py) = (dx.wrapping_add(cx), dy.wrapping_add(cy));
        let len = length((-dx, -dy));
        let steps = (len / 128).min(0x19).max(10);
        let (sx, sy) = if len != 0 { ((-dx << 7) / len, (-dy << 7) / len) } else { (0, 0) };
        let mut found = None;
        for _ in 0..steps {
            if passable(px >> 8, py >> 8)? {
                found = Some(((px & !0xff) | 0x80, (py & !0xff) | 0x80));
                break;
            }
            px = px.wrapping_add(sx);
            py = py.wrapping_add(sy);
        }
        out.push(found.unwrap_or((px, py)));
    }
    Ok(out)
}
