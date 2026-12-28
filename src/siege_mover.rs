//! The straight-order movement of the Wall Wrecker and Log Launcher: trace a line toward the goal up to the first
//! building in the way, path to that point, and attack the building if the path has no walls.
use super::mem::{Ptr, R, missing};
use super::object::hp_0_test;
use super::path_plan::{PlanCalls, pathfinder_flags};
use super::step::is_siege;

/// Trace step along the major axis, 1/512 tile.
const STEP: i32 = 0x20;

/// Plans the siege machine's path to `goal` and returns the nodes laid.
pub fn siege_mover(c: &mut impl PlanCalls, mov: Ptr, goal: (i32, i32)) -> R<Vec<(i32, i32)>> {
    let pos = (c.i32(mov, 0x70, "mov+0x70 position")?, c.i32(mov, 0x74, "mov+0x74 position")?);
    // The line trace only treats walls specially for an owner that is not a siege machine.
    let pm = c.ptr(mov, 0x18, "mov+0x18 P owner")?;
    let owner = c.ptr(pm, 8, "mov+0x8 owner")?;
    let walls = !is_siege(c, owner)?;
    let (hit, end) = line_trace(c, pos, goal, walls)?;
    c.set_i32(mov, 0x78, end.0, "mov+0x78 trace end")?;
    c.set_i32(mov, 0x7c, end.1, "mov+0x7c trace end")?;
    let nodes = pathfinder_flags(c, mov, end, true)?;
    if c.path_walls(mov)? != 0 {
        return Ok(nodes);
    }
    c.add_wall(mov, hit)?;
    c.set_i32(mov, 0xcc, 1, "mov+0xcc wall count")?;
    c.set_i32(mov, 0xdc, 1, "mov+0xdc wall distance count")?;
    Ok(nodes)
}

/// Returns the building hit (0 if none) and the end point of the trace.
fn line_trace(c: &mut impl PlanCalls, from: (i32, i32), to: (i32, i32), walls: bool) -> R<(Ptr, (i32, i32))> {
    let (dx, dy) = (to.0.wrapping_sub(from.0), to.1.wrapping_sub(from.1));
    let (ax, ay) = (dx.unsigned_abs(), dy.unsigned_abs());
    let sign = |v: i32| if v > 0 { STEP } else { -STEP };
    let frac = |v: i32, a: u32| if a != 0 { v.wrapping_mul(STEP) / a as i32 } else { 0 };
    let (sx, sy, n) = if ay < ax {
        (sign(dx), frac(dy, ax), dx / sign(dx))
    } else if ax < ay {
        (frac(dx, ay), sign(dy), dy / sign(dy))
    } else {
        (sign(dx), sign(dy), dx / sign(dx))
    };
    if n <= 0 {
        return Ok((0, to));
    }
    if walls {
        return missing("unsupported wall branch (non-siege straight mover, building vt+0xc8)");
    }
    let (w, h) = c.map_tiles()?;
    let (mut x, mut y) = (from.0.wrapping_add(sx), from.1.wrapping_add(sy));
    let mut last = (-1, -1);
    for _ in 0..n {
        let t = (x >> 9, y >> 9);
        if t != last {
            last = t;
            if t.0 < w && (x | y) >> 9 >= 0 && t.1 < h && c.tile_mask(t.0, t.1)? & 0xf != 0 {
                for o in c.tile_list(t.0, t.1)? {
                    if c.get_type(o)? == 0 && hp_0_test(c, o)? {
                        return Ok((o, (x.wrapping_sub(sx), y.wrapping_sub(sy))));
                    }
                }
            }
        }
        x = x.wrapping_add(sx);
        y = y.wrapping_add(sy);
    }
    Ok((0, to))
}
