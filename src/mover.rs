//! The path follower's 16 ms step: how a unit advances along its path, at what speed, and where its position is set.
use super::bunker::start_leap_marked;
use super::combat_tick::{dt_gate, frozen};
use super::fire_aim::set_length;
use super::gather_key::len2;
use super::leap::leap_step;
use super::mem::{Mem, Ptr, R, missing};
use super::object::hitpoint_getter;
use super::push::push_step;
use super::step::DEF_SIEGE;
use super::tick_calls::TickCalls;

pub trait MoveCalls: TickCalls {
    /// Node `idx` (0 = goal, count − 1 = next) of the path array [mov +0x90], as it was at t.
    fn path_node(&mut self, mov: Ptr, idx: i32) -> R<(i32, i32)>;
    /// Whether a half-tile subtile is passable.
    fn passable(&mut self, mov: Ptr, sx: i32, sy: i32) -> R<bool>;
    /// The tile map's size in tiles (+0 / +4).
    fn map_tiles(&mut self) -> R<(i32, i32)>;
    /// Objects on tile (tx, ty), which must be inside the map.
    fn tile_list(&mut self, tx: i32, ty: i32) -> R<Vec<Ptr>>;
    /// char +0x128 pets (data +0, count +0xc; heap), in list order.
    fn pets(&mut self, owner: Ptr) -> R<Vec<Ptr>>;
    /// Tile (tx, ty) +0xa subtile-blocked bits, inside the map.
    fn tile_mask(&mut self, tx: i32, ty: i32) -> R<u8>;
    /// Runs at the path end of a ground unit with a waypoint list.
    fn patrol_leg(&mut self, mov: Ptr) -> R<()>;
    /// A plan laid `nodes` (goal first) as the path array.
    fn lay_path(&mut self, mov: Ptr, nodes: &[(i32, i32)]) -> R<()>;
}

/// Vector length, with the squared length saturated.
pub fn length(v: (i32, i32)) -> i32 {
    let sq = len2(v.0, v.1);
    if sq == i32::MAX { 0xffff } else { crate::geom::isqrt(sq as i64) as i32 }
}

pub fn atan2deg(v: (i32, i32)) -> i32 {
    crate::client_trig::atan2deg(v.0, v.1) as i32
}

/// True for a walking unit whose every path node is on a passable subtile.
pub fn path_clear(c: &mut impl MoveCalls, mov: Ptr) -> R<bool> {
    let n = c.i32(mov, 0x9c, "mov+0x9c path count")?;
    if n == 0 || c.u8(mov, 0x68, "mov+0x68 no goal")? != 0 || c.i32(mov, 0xa0, "mov+0xa0 base speed")? < 1 {
        return Ok(false);
    }
    if c.u8(mov, 0x131, "mov+0x131")? != 0 || c.u8(mov, 0x1a4, "mov+0x1a4")? != 0 {
        return Ok(false);
    }
    for i in 0..n.max(0) {
        let (x, y) = c.path_node(mov, i)?;
        if !c.passable(mov, x >> 8, y >> 8)? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn pair(c: &mut impl MoveCalls, mov: Ptr, off: u64, what: &str) -> R<(i32, i32)> {
    Ok((c.i32(mov, off, what)?, c.i32(mov, off + 4, what)?))
}

fn set_pair(c: &mut impl MoveCalls, mov: Ptr, off: u64, v: (i32, i32), what: &str) -> R<()> {
    c.set_i32(mov, off, v.0, what)?;
    c.set_i32(mov, off + 4, v.1, what)
}

pub fn speed(c: &mut impl MoveCalls, mov: Ptr) -> R<i32> {
    let base = c.i32(mov, 0xa0, "mov+0xa0 base speed")?;
    if base == 0 {
        return Ok(0);
    }
    let mut boost = c.i32(mov, 0xf8, "mov+0xf8 speed boost")?;
    for off in [0xfc, 0x100] {
        boost = boost.max(c.i32(mov, off, "mov+0xfc speed boost")?);
    }
    let bonus = c.i32(mov, 0xa4, "mov+0xa4 speed bonus")?.wrapping_add(base);
    let mut u = boost.max(0).wrapping_add(base).max(bonus);
    for off in [0x104, 0x108, 0x10c] {
        let s = c.i32(mov, off, "mov+0x104 slow")?;
        if s < 0 {
            u = (s + 100).wrapping_mul(u) / 100;
        }
    }
    let pm = c.ptr(mov, 0x18, "mov+0x18 P owner")?;
    if pm != 0 {
        let owner = c.ptr(pm, 8, "mov+0x8 owner")?;
        u = dt_gate(c, owner, u)?;
        let hp = hitpoint_getter(c, owner)?;
        if hp != 0 && c.i32(hp, 0x14, "hp+0x14 team")? == 1 && c.get_type(owner)? == 1 {
            let data = c.ptr(owner, 0x18, "obj+0x18 data")?;
            if c.def_word(data, 0x292, "CharacterData vt+0xe0 IsUnderground (+0x292)")? & 1 != 0 {
                u = c.global_i32(0x680)?.wrapping_mul(u) / 100;
            }
        }
    }
    Ok(u.max(0))
}

pub fn set_position(c: &mut impl MoveCalls, mov: Ptr, x: i32, y: i32) -> R<()> {
    let pm = c.ptr(mov, 0x18, "mov+0x18 P owner")?;
    let pos = pair(c, mov, 0x70, "mov+0x70 position")?;
    let free = pm == 0
        || c.u8(pm, 0x199, "mov+0x199 flying")? != 0
        || c.i32(pm, 0x160, "mov+0x160 jump spell")? > 0
        || c.u8(pm, 0x198, "mov+0x198 straight")? != 0
        || c.u8(mov, 0x64, "mov+0x64")? != 0
        || c.u8(pm, 0x19a, "mov+0x19a no-clip")? != 0
        || (x >> 8 == pos.0 >> 8 && ((pos.1 ^ y) as u32) < 0x100);
    if free || c.passable(mov, x >> 8, y >> 8)? {
        return set_pair(c, mov, 0x70, (x, y), "mov+0x70 position");
    }
    let owner = c.ptr(pm, 8, "mov+0x8 owner")?;
    let data = c.ptr(owner, 0x18, "obj+0x18 data")?;
    // Jumping when hit is a global setting and never applies to siege machines.
    if c.global_u8(0x32a)? != 0 && c.def_word(data, DEF_SIEGE, "CharacterData siege (vt+0xd8)")? == 0
        && jumpable_tile(c, (x >> 8) / 2, (y >> 8) / 2)? {
        set_pair(c, mov, 0x70, (x, y), "mov+0x70 position")?;
        return start_leap_marked(c, owner, 0x80);
    }
    if c.global_u8(0x32b)? != 0 {
        return missing("unsupported slide along obstacles (SLIDE_ALONG_OBSTACLES)");
    }
    let clamp = |v: i32, p: i32| v.min(p | 0xff).max(p & !0xff);
    set_pair(c, mov, 0x70, (clamp(x, pos.0), clamp(y, pos.1)), "mov+0x70 position")
}

/// A wall on tile (tx, ty) under a Jump spell (+0x120 > 0).
fn jumpable_tile(c: &mut impl MoveCalls, tx: i32, ty: i32) -> R<bool> {
    let (w, h) = c.map_tiles()?;
    if w <= tx || (tx | ty) < 0 || ty >= h {
        return missing("slide jump test off the tile map (null tile)");
    }
    for o in c.tile_list(tx, ty)? {
        if c.i32(o, 0x120, "wall+0x120 jumped")? > 0 {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Six modifier durations (sub-steps) +0xe0..+0xf4; each zeroes its value (+0xf8..+0x10c) when it reaches 0.
fn modifier_timers(c: &mut impl MoveCalls, mov: Ptr) -> R<()> {
    for k in 0..6u64 {
        let n = c.i32(mov, 0xe0 + 4 * k, "mov+0xe0 modifier duration")?;
        if n > 0 {
            c.set_i32(mov, 0xe0 + 4 * k, n - 1, "mov+0xe0 modifier duration")?;
            if n == 1 {
                c.set_i32(mov, 0xf8 + 4 * k, 0, "mov+0xf8 modifier value")?;
            }
        }
    }
    Ok(())
}

/// The walk along the path: progress + v; a reached node pops and the overshoot carries into the next segment.
fn walk(c: &mut impl MoveCalls, mov: Ptr, mut v: i32) -> R<()> {
    let mut count = c.i32(mov, 0x9c, "mov+0x9c path count")?;
    loop {
        let node = c.path_node(mov, count - 1)?;
        let seg = c.i32(mov, 0xb4, "mov+0xb4 segment length")?;
        let prog = c.i32(mov, 0xb8, "mov+0xb8 progress")?.wrapping_add(v);
        let left = prog.wrapping_sub(seg);
        c.set_i32(mov, 0xb8, prog, "mov+0xb8 progress")?;
        if prog < seg {
            let start = pair(c, mov, 0xac, "mov+0xac segment start")?;
            let off = set_length((node.0.wrapping_sub(start.0), node.1.wrapping_sub(start.1)), prog);
            set_pair(c, mov, 0x78, off, "mov+0x78 segment vector")?;
            if c.u8(mov, 0x67, "mov+0x67")? != 0 && c.ptr(mov, 0x18, "mov+0x18 P owner")? == 0 {
                return missing("unsupported ownerless subtile clamp");
            }
            return set_position(c, mov, off.0.wrapping_add(start.0), off.1.wrapping_add(start.1));
        }
        set_position(c, mov, node.0, node.1)?;
        count -= 1;
        c.set_i32(mov, 0x9c, count, "mov+0x9c path count")?;
        let path_left = c.i32(mov, 0xa8, "mov+0xa8 path left")?;
        c.set_i32(mov, 0xa8, path_left.wrapping_sub(seg), "mov+0xa8 path left")?;
        c.set_i32(mov, 0xb8, 0, "mov+0xb8 progress")?;
        if count == 0 {
            c.set_i32(mov, 0xa8, 0, "mov+0xa8 path left")?;
            c.set_i32(mov, 0xb4, 0, "mov+0xb4 segment length")?;
            if c.ptr(mov, 0x28, "mov+0x28 patrol list")? != 0 {
                return c.patrol_leg(mov);
            }
            return Ok(());
        }
        let start = pair(c, mov, 0x70, "mov+0x70 position")?;
        set_pair(c, mov, 0xac, start, "mov+0xac segment start")?;
        let next = c.path_node(mov, count - 1)?;
        let vec = (next.0.wrapping_sub(start.0), next.1.wrapping_sub(start.1));
        set_pair(c, mov, 0x78, vec, "mov+0x78 segment vector")?;
        c.set_i32(mov, 0x6c, atan2deg(vec), "mov+0x6c heading")?;
        c.set_i32(mov, 0xb4, length(vec), "mov+0xb4 segment length")?;
        if left < 1 {
            return Ok(());
        }
        v = left;
    }
}

/// Stunned or frozen with a path: the whole path is dropped.
fn clear_on_stun(c: &mut impl MoveCalls, mov: Ptr) -> R<()> {
    let pm = c.ptr(mov, 0x18, "mov+0x18 P owner")?;
    if pm == 0 {
        return Ok(());
    }
    let owner = c.ptr(pm, 8, "mov+0x8 owner")?;
    if !frozen(c, owner)? || c.i32(mov, 0x9c, "mov+0x9c path count")? == 0 {
        return Ok(());
    }
    clear_path(c, mov)
}

pub fn clear_path(c: &mut impl Mem, mov: Ptr) -> R<()> {
    for (off, what) in [(0xcc, "mov+0xcc wall count"), (0xdc, "mov+0xdc wall distance count"), (0x9c, "mov+0x9c path count"),
                        (0xa8, "mov+0xa8 path left"), (0x114, "mov+0x114 path length at plan"),
                        (0xb4, "mov+0xb4 segment length"), (0xb8, "mov+0xb8 progress")] {
        c.set_i32(mov, off, 0, what)?;
    }
    c.write(mov + 0x68, 1, 0, "mov+0x68")?;
    c.write(mov + 0x131, 1, 0, "mov+0x131")
}

pub fn integrate(c: &mut impl MoveCalls, mov: Ptr) -> R<()> {
    modifier_timers(c, mov)?;
    let pause = c.i32(mov, 0x110, "mov+0x110 pause")?;
    if pause >= 1 {
        return c.set_i32(mov, 0x110, pause - 0x10, "mov+0x110 pause");
    }
    let pm = c.ptr(mov, 0x18, "mov+0x18 P owner")?;
    let pushed = c.i32(mov, 0x128, "mov+0x128 push ms")? >= 1 || c.i32(mov, 0x12c, "mov+0x12c push magnitude")? >= 1;
    let held = pm != 0 && c.u8(pm, 0x19c, "mov+0x19c on blocked")? != 0 && c.u8(mov, 0x130, "mov+0x130")? == 0;
    if c.i32(mov, 0x5c, "mov+0x5c leap remaining")? >= 1 {
        leap_step(c, mov)?;
    } else if pushed && !held {
        push_step(c, mov)?;
    } else if c.i32(mov, 0x9c, "mov+0x9c path count")? != 0 {
        let v = speed(c, mov)?;
        if v > 0 {
            walk(c, mov, v)?;
        }
    }
    clear_on_stun(c, mov)?;
    for (t, z) in [(0x40, 0x34), (0x44, 0x38), (0x48, 0x3c)] {
        let n = c.i32(mov, t, "mov+0x40 timer")?;
        if n > 0 {
            c.set_i32(mov, t, n - 0x10, "mov+0x40 timer")?;
            if n <= 0x10 {
                c.set_i32(mov, t, 0, "mov+0x40 timer")?;
                c.set_i32(mov, z, 0, "mov+0x34 timer value")?;
            }
        }
    }
    Ok(())
}
