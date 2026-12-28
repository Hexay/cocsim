//! A home village walker at the end of its path heads for the next point of its waypoint loop, trying each once until a
//! path is found, then stands.
use super::hit::in_battle;
use super::mem::{Ptr, R};
use super::path_plan::{PlanCalls, pathfinder, straight_path};
use super::patrol_points::footprint;
use crate::client_trig::sin1024;

pub trait LegCalls: PlanCalls {
    fn loop_points(&mut self, mov: Ptr) -> R<Vec<(i32, i32)>>;
}

/// Moves a blocked point toward the home centre until it is passable or tries run out, then snaps it to the subtile
/// centre.
fn settle(c: &mut impl PlanCalls, (mut x, mut y): (i32, i32), (cx, cy): (i32, i32)) -> R<(i32, i32)> {
    let (dx, dy) = (cx - x, cy - y);
    let len = crate::geom::isqrt(dx as i64 * dx as i64 + dy as i64 * dy as i64) as i32;
    let steps = (len / 128).clamp(10, 25);
    let (sx, sy) = if len == 0 { (0, 0) } else { (dx * 128 / len, dy * 128 / len) };
    if !c.load_passable(x >> 8, y >> 8)? {
        for i in 0.. {
            (x, y) = (x + sx, y + sy);
            if i == steps - 1 {
                return Ok((x, y));
            }
            if c.load_passable(x >> 8, y >> 8)? {
                break;
            }
        }
    }
    Ok(((x & !0xff) | 0x80, (y & !0xff) | 0x80))
}

/// Waypoint loop for a square home: four diagonal points around the centre, shifted by the sub-step at which the list
/// was built.
pub fn home_loop_points(c: &mut impl PlanCalls, home: Ptr, step: i32) -> R<Vec<(i32, i32)>> {
    let f = footprint(c, home)?;
    let (cx, cy) = (f.x + (f.w << 8), f.y + (f.h << 8));
    let r = f.w.max(3) as i64 * 512;
    let s = step as i64;
    let (ox, oy) = (cx + ((s * 127) & 0x3ff) as i32 - 512, cy + ((s * 271) & 0x3ff) as i32 - 512);
    let mut out = Vec::with_capacity(4);
    for (ax, ay) in [(135, 45), (225, 135), (315, 225), (405, 315)] {
        let p = (ox + (sin1024(ax) * r / 1024) as i32, oy + (sin1024(ay) * r / 1024) as i32);
        out.push(settle(c, p, (cx, cy))?);
    }
    Ok(out)
}

pub fn comp_b8(c: &mut impl LegCalls, obj: Ptr) -> R<Ptr> {
    let p = c.ptr(obj, 0xb8, "obj+0xb8 component")?;
    Ok(if p == 0 || c.u8(obj, 0x36, "obj+0x36 component bits")? & 1 == 0 { 0 } else { p })
}

pub fn next_waypoint_leg(c: &mut impl LegCalls, mov: Ptr, level: Ptr) -> R<()> {
    if c.ptr(mov, 0x28, "mov+0x28 waypoint list")? == 0
        || c.i32(mov, 0xa8, "mov+0xa8 path left")? != c.i32(mov, 0xb8, "mov+0xb8 progress")? {
        return Ok(());
    }
    let pts = c.loop_points(mov)?;
    let n = pts.len() as i32;
    if n < 1 {
        return Ok(());
    }
    let mut tries = n;
    loop {
        let idx = (c.i32(mov, 0x30, "mov+0x30 waypoint")? + 1) % n;
        c.set_i32(mov, 0x30, idx, "mov+0x30 waypoint")?;
        let to = pts[idx as usize];
        let pm = c.ptr(mov, 0x18, "mov+0x18 P owner")?;
        if pm != 0 && c.u8(pm, 0x199, "mov+0x199 flying")? != 0 {
            straight_path(c, mov, to)?;
            break;
        }
        let found = !pathfinder(c, mov, to)?.is_empty();
        tries -= 1;
        if found || tries == 0 {
            break;
        }
    }
    let home = c.ptr(mov, 0x118, "mov+0x118 home")?;
    if home == 0 || comp_b8(c, home)? == 0 {
        return Ok(());
    }
    let (m, base) = if in_battle(c, level)? { (200, 100) } else { (3000, 5000) };
    // The sub-step before it is advanced.
    let t = c.frame_sub_step(level)?;
    c.set_i32(mov, 0x110, t % m + base, "mov+0x110 stand")
}
