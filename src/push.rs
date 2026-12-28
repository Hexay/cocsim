//! Pushes such as Tornado pull and Spring Trap or bounce knockback, including how a pushed unit slides along blocked
//! ground.
use super::forced_drop::forced_drop;
use super::leap::leap_end_wind_reset;
use super::mem::{Ptr, R};
use super::mover::{MoveCalls, set_position};
use super::object::combat_getter;
use super::target_tests::is_wall;
use super::trap_tick::snap_passable;

/// Off the map counts as blocked.
fn open(c: &mut impl MoveCalls, mov: Ptr, (w, h): (i32, i32), x: i32, y: i32) -> R<bool> {
    let (sx, sy) = (x >> 8, y >> 8);
    let (tx, ty) = (sx / 2, sy / 2);
    if tx >= w || (tx | ty) < 0 || ty >= h {
        return Ok(false);
    }
    c.passable(mov, sx, sy)
}

/// Whether the tile at (x, y) has a wall.
fn on_wall(c: &mut impl MoveCalls, (w, h): (i32, i32), x: i32, y: i32) -> R<bool> {
    let (tx, ty) = (x >> 9, y >> 9);
    if tx >= w || (tx | ty) < 0 || ty >= h {
        return Ok(false);
    }
    for o in c.tile_list(tx, ty)? {
        if is_wall(c, o)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Returns the farthest point reached. `through` also crosses wall tiles.
pub fn collision_move(c: &mut impl MoveCalls, mov: Ptr, from: (i32, i32), to: (i32, i32), through: bool)
                      -> R<(i32, i32)> {
    let map = c.map_tiles()?;
    let (dx, dy) = (to.0.wrapping_sub(from.0), to.1.wrapping_sub(from.1));
    let (ax, ay) = (dx.unsigned_abs(), dy.unsigned_abs());
    let sign = |d: i32| if d > 0 { 0x40 } else { -0x40 };
    let (sx, sy, n) = if ay < ax {
        (sign(dx), dy.wrapping_mul(0x40) / ax as i32, dx / sign(dx))
    } else if ax < ay {
        (dx.wrapping_mul(0x40) / ay as i32, sign(dy), dy / sign(dy))
    } else {
        (sign(dx), sign(dy), dx / sign(dx))
    };
    let mut out = from;
    if n == 0 {
        if (through && on_wall(c, map, to.0, to.1)?) || open(c, mov, map, to.0, to.1)? {
            out = to;
        }
        return Ok(out);
    }
    let (mut x, mut y) = (from.0.wrapping_add(sx), from.1.wrapping_add(sy));
    for _ in 0..n.max(0) {
        if !(through && on_wall(c, map, x, y)?) && !open(c, mov, map, x, y)? {
            break;
        }
        out = (x, y);
        x = x.wrapping_add(sx);
        y = y.wrapping_add(sy);
    }
    Ok(out)
}

/// One 16 ms push sub-step.
pub fn push_step(c: &mut impl MoveCalls, mov: Ptr) -> R<()> {
    let ms = c.i32(mov, 0x128, "mov+0x128 push ms")?.wrapping_sub(0x10);
    c.set_i32(mov, 0x128, ms, "mov+0x128 push ms")?;
    let pm = c.ptr(mov, 0x18, "mov+0x18 P owner")?;
    let p = (c.i32(mov, 0x70, "mov+0x70 position")?, c.i32(mov, 0x74, "mov+0x74 position")?);
    let mag = c.i32(mov, 0x12c, "mov+0x12c push magnitude")?;
    let d = (c.i32(mov, 0x120, "mov+0x120 push dx")?, c.i32(mov, 0x124, "mov+0x124 push dy")?);
    let to = (mag.wrapping_mul(d.0) / 100 + p.0, d.1.wrapping_mul(mag) / 100 + p.1);
    let mut at = to;
    if c.u8(pm, 0x199, "mov+0x199 flying")? == 0 && c.u8(pm, 0x19a, "mov+0x19a no-clip")? == 0 {
        let through = c.u8(mov, 0x130, "mov+0x130")? != 0;
        at = collision_move(c, mov, p, to, through)?;
        if at != to {
            let along_x = collision_move(c, mov, at, (to.0, at.1), through)?.0;
            let along_y = collision_move(c, mov, at, (at.0, to.1), through)?.1;
            let (ex, ey) = (along_x.wrapping_sub(at.0).unsigned_abs(), along_y.wrapping_sub(at.1).unsigned_abs());
            at = if ey <= ex { (along_x, at.1) } else { (at.0, along_y) };
        }
    }
    // the out point is the segment vector's slot (P + 0x60)
    c.set_i32(mov, 0x78, at.0, "mov+0x78 segment vector")?;
    c.set_i32(mov, 0x7c, at.1, "mov+0x7c segment vector")?;
    set_position(c, mov, at.0, at.1)?;
    if ms >= 1 {
        return Ok(());
    }
    c.set_i32(mov, 0x128, 0, "mov+0x128 push ms")?;
    let left = mag.wrapping_sub(5);
    if left > 0 {
        return c.set_i32(mov, 0x12c, left, "mov+0x12c push magnitude");
    }
    c.set_i32(mov, 0x12c, 0, "mov+0x12c push magnitude")?;
    push_end(c, mov, pm)
}

/// A push through walls that ends on a blocked subtile snaps to open ground. The unit then drops its target, re-plans
/// and resets its wind-up.
fn push_end(c: &mut impl MoveCalls, mov: Ptr, pm: Ptr) -> R<()> {
    if c.u8(mov, 0x130, "mov+0x130")? != 0 {
        let p = (c.i32(mov, 0x70, "mov+0x70 position")?, c.i32(mov, 0x74, "mov+0x74 position")?);
        let map = c.map_tiles()?;
        if !open(c, mov, map, p.0, p.1)? && let Some(q) = snap_passable(c, p.0, p.1, 0x200)? {
            c.set_i32(mov, 0x78, q.0, "mov+0x78 segment vector")?;
            c.set_i32(mov, 0x7c, q.1, "mov+0x7c segment vector")?;
            set_position(c, mov, q.0, q.1)?;
        }
    }
    let owner = c.ptr(pm, 8, "mov+0x8 owner")?;
    let combat = combat_getter(c, owner)?;
    if combat == 0 {
        return Ok(());
    }
    forced_drop(c, combat, -1, false, false)?;
    c.replan(pm)?;
    leap_end_wind_reset(c, combat)
}
