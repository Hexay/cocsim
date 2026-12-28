//! Sends a hut's defenders home: each gets a new waypoint loop and walks straight to its nearest point.
use super::mem::{Ptr, R};
use super::path_plan::{pathfinder, pos, straight_path};
use super::waypoint_leg::{LegCalls, home_loop_points};

/// The `i`-th defender of `home`, movement `mov`. `list`: the new waypoint list; its points are returned for the
/// host to keep (mov +0x28 is a heap list).
pub fn re_home(c: &mut impl LegCalls, mov: Ptr, home: Ptr, i: i32, list: u64) -> R<Vec<(i32, i32)>> {
    let level = c.ptr(home, 8, "bld+0x8 level")?;
    let step = c.i32(level, 0x60, "level+0x60 sub-step")?.wrapping_add(i);
    if c.ptr(mov, 0x118, "mov+0x118 home")? == 0 {
        c.write(mov + 0x118, 8, home, "mov+0x118 home")?;
    }
    let points = home_loop_points(c, home, step)?;
    c.write(mov + 0x28, 8, list, "mov+0x28 waypoint list")?;
    // the client shifts the 1/512-tile position as if it were 16.16, so it measures from the map corner
    let at = pos(c, mov)?;
    let at = (at.0 >> 16, at.1 >> 16);
    let d2 = |p: (i32, i32)| {
        let (dx, dy) = (p.0.wrapping_sub(at.0), p.1.wrapping_sub(at.1));
        dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy))
    };
    let mut best = (0, i32::MAX);
    for (k, &p) in points.iter().enumerate().skip(1) {
        if d2(p) < best.1 {
            best = (k, d2(p));
        }
    }
    c.set_i32(mov, 0x30, best.0 as i32, "mov+0x30 waypoint")?;
    let pm = c.ptr(mov, 0x18, "mov+0x18 P owner")?;
    if pm != 0 && c.u8(pm, 0x199, "mov+0x199 flying")? != 0 {
        straight_path(c, mov, points[best.0])?;
    } else {
        pathfinder(c, mov, points[best.0])?;
    }
    Ok(points)
}
