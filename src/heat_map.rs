//! A heat map of a hero's natural approach to its target, used to penalize goal points away from it.
use super::astar::{AstarCalls, passable};
use super::goal_score::Ctx;
use super::mem::R;
use super::vt::box_point;

/// globals +0x320 TEMPERATURE_MAP_VISION_MULTIPLIER, +0x324 TEMPERATURE_MAP_VISION_OFFSET.
const G_VISION_MULT: u64 = 0x320;
const G_VISION_OFFSET: u64 = 0x324;

pub struct Heat {
    n: i32,
    heat: Vec<i32>,
    max: i32,
}

/// 256·max + 106·min of a subtile offset.
fn oct(dx: i32, dy: i32) -> i32 {
    dx.wrapping_add(dy).wrapping_mul(0x100).wrapping_sub(0x96 * dx.min(dy))
}

/// |cell − closest(cell centre)| in subtiles.
fn gap(c: &mut impl AstarCalls, x: &Ctx, sx: i32, sy: i32) -> R<(i32, i32, (i32, i32))> {
    let q = box_point(c, sx << 8 | 0x80, sy << 8 | 0x80, x.t)?;
    Ok(((sx - (q.0 >> 8)).abs(), (sy - (q.1 >> 8)).abs(), q))
}

/// Passable, or a tile with +0xb bit 0 (a jumped wall).
fn walkable(c: &mut impl AstarCalls, sx: i32, sy: i32) -> R<bool> {
    if passable(c, sx, sy)? {
        return Ok(true);
    }
    let (w, h) = c.map_size()?;
    let (tx, ty) = (sx >> 1, sy >> 1);
    Ok(tx < w && ty < h && c.tile(tx, ty)?.flags & 1 != 0)
}

/// Best-first flood from the owner toward the target.
pub fn build(c: &mut impl AstarCalls, x: &Ctx) -> R<Heat> {
    let level = c.ptr(x.owner, 8, "obj+0x8 level")?;
    let n = c.i32(level, 0x18, "level+0x18 map width")? >> 8;
    let size = (n.max(0) * n.max(0)) as usize;
    let mut heat = vec![-1i32; size];
    let mut seen = vec![false; size];
    let (ux, uy) = (c.i32(x.owner, 0x20, "obj+0x20 x")?, c.i32(x.owner, 0x24, "obj+0x24 y")?);
    let (sx, sy) = (ux >> 8, uy >> 8);
    let q = box_point(c, ux, uy, x.t)?;
    let (dx, dy) = ((sx - (q.0 >> 8)).abs(), (sy - (q.1 >> 8)).abs());
    let base = c.global_i32(G_VISION_OFFSET)?.wrapping_mul(0x200)
        .wrapping_add(x.r.wrapping_mul(c.global_i32(G_VISION_MULT)?));
    let mut level_v = base.max(oct(dx, dy));
    let start = sy + sx * n;
    let (mut mult, mut max) = (3, 0);
    if !(0..size as i32).contains(&start) {
        return Ok(Heat { n, heat, max });
    }
    let (mut lo, mut hi) = (start, start);
    heat[start as usize] = level_v;
    seen[start as usize] = true;
    let mut stack = vec![start];
    loop {
        if stack.is_empty() {
            level_v = 0;
            for i in lo..=hi {
                let v = heat[i as usize];
                if seen[i as usize] || v <= 0 || v < level_v {
                    continue;
                }
                if v > level_v {
                    stack.clear();
                    level_v = v;
                }
                stack.push(i);
            }
            if level_v == 0 {
                break;
            }
            stack.iter().for_each(|&i| seen[i as usize] = true);
        }
        let idx = stack.pop().unwrap();
        let (cx, cy) = (idx / n, idx % n);
        let (dx, dy, q) = gap(c, x, cx, cy)?;
        if max == 0 {
            let ex = q.0.clamp(cx << 8, cx << 8 | 0xff).wrapping_sub(q.0);
            let ey = q.1.clamp(cy << 8, cy << 8 | 0xff).wrapping_sub(q.1);
            if (ex.wrapping_mul(ex).wrapping_add(ey.wrapping_mul(ey)) as u32) < x.r.wrapping_mul(x.r) as u32 {
                mult *= 3;
                max = level_v;
            }
        }
        let here = heat[idx as usize];
        for ox in -1..=1 {
            let nx = cx + ox;
            if !(0..n).contains(&nx) {
                continue;
            }
            for oy in -1..=1 {
                let ny = cy + oy;
                let i = nx * n + ny;
                if (ox == 0 && oy == 0) || !(0..n).contains(&ny) || seen[i as usize] || !walkable(c, nx, ny)? {
                    continue;
                }
                let (ax, ay, _) = gap(c, x, nx, ny)?;
                let step = if ox != 0 && oy != 0 { -0x16a } else { -0x100 };
                let v = heat[i as usize].max(here.wrapping_add(
                    (step + oct(dx, dy) - oct(ax, ay)).wrapping_mul(mult)));
                heat[i as usize] = v;
                if v >= 1 {
                    (lo, hi) = (lo.min(i), hi.max(i));
                }
                if v == level_v {
                    stack.push(i);
                    seen[i as usize] = true;
                }
            }
        }
    }
    Ok(Heat { n, heat, max })
}

pub fn lookup(h: &Heat, px: i32, py: i32, p: i32) -> i32 {
    if h.max < 1 {
        return p;
    }
    let i = h.n.wrapping_mul(px >> 8).wrapping_add(py >> 8);
    let v = h.heat.get(i as usize).copied().unwrap_or(-1);
    (h.max.wrapping_sub(v)).max(0).wrapping_mul(p) / h.max
}
