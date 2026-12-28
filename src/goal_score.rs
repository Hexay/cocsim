//! Scores a ground goal candidate as free (0), invalid (1) or on a wall (2), and keeps the best one.
use super::astar::{AstarCalls, INF, passable, subtile_cost};
use super::gather_key::{len2, octile};
use super::goal_map::{Rooms, hits, walk_to_passable};
use super::heat_map::{self, Heat};
use std::cell::RefCell;
use super::mem::{Ptr, R, missing};
use super::object::{combat_getter, hp_0_test, movement_getter};
use super::pierce_victim::stateless_hash;
use super::range::attack_range;
use super::step::kill_switch;
use super::target_tests::is_wall;
use super::vt::{data_type, inset, x, y};

const G_JUMP_WEIGHTS: u64 = 0x89;
const G_PREFERS_4: u64 = 0x310;
const G_TIGHTER: u64 = 0x312;
const G_BLOCKED: u64 = 0x318;
const G_MAYBE: u64 = 0x31c;
const G_HEAT: u64 = 0x62d;
/// KillSwitches +0x54 MinRangeForAvoidingWallsInAttackPositionSelection.
const KS_MIN_RANGE: u64 = 0x54;

pub struct Ctx {
    pub mov: Ptr,
    pub owner: Ptr,
    pub t: Ptr,
    pub r: i32,
    /// The position the unit is scored from.
    pub unit: (i32, i32),
    pub c: (i32, i32),
    pub rooms: std::sync::Arc<Rooms>,
    /// ctx +0x38 / +0x40: the hero heat map, built on first lookup
    pub heat: RefCell<Option<Heat>>,
}

pub fn special_mode(c: &mut impl AstarCalls, level: Ptr) -> R<bool> {
    let a = c.ptr(level, 0x258, "level+0x258")?;
    if a != 0 {
        return Ok(c.u8(a, 0x1cc, "[level+0x258]+0x1cc")? != 0);
    }
    let b = c.ptr(level, 0x48, "level+0x48 home avatar")?;
    if b == 0 {
        return Ok(false);
    }
    match c.u8(b, 0x240, "[level+0x48]+0x240") {
        Ok(v) => Ok(v != 0),
        Err(_) => Ok(c.global_u8(AVATAR_SPECIAL)? != 0),
    }
}

/// Not a game data column: a home avatar setting. Assumed: 0 in wars.
const AVATAR_SPECIAL: u64 = 0x30000;

fn ground(c: &mut impl AstarCalls, mov: Ptr) -> R<bool> {
    Ok(c.u8(mov, 0x199, "mov+0x199 flying")? == 0 && c.u8(mov, 0x198, "mov+0x198 underground")? == 0
        && c.u8(mov, 0x19a, "mov+0x19a no-clip")? == 0)
}

fn jump_limit(c: &mut impl AstarCalls) -> R<i32> {
    Ok(if c.global_u8(G_JUMP_WEIGHTS)? != 0 { 10000 } else { 0 })
}

fn owner_rooms(c: &mut impl AstarCalls, x: &Ctx, p: (i32, i32)) -> R<Option<((u16, u16), (u16, u16))>> {
    let (ox, oy) = (c.i32(x.owner, 0x20, "obj+0x20 x")? >> 9, c.i32(x.owner, 0x24, "obj+0x24 y")? >> 9);
    Ok(x.rooms.at(ox, oy).zip(x.rooms.at(p.0 >> 9, p.1 >> 9)))
}

fn is_hero(c: &mut impl AstarCalls, owner: Ptr) -> R<bool> {
    let data = c.ptr(owner, 0x18, "obj+0x18 data")?;
    Ok(data_type(c, data)? == 0x1b)
}

pub fn score(c: &mut impl AstarCalls, x: &Ctx, d: (i32, i32), arc: bool) -> R<i32> {
    let (mov, owner) = (x.mov, x.owner);
    let level = c.ptr(x.t, 8, "obj+0x8 level")?;
    let (w, h) = (c.i32(level, 0x18, "level+0x18 map width")?, c.i32(level, 0x1c, "level+0x1c map height")?);
    let clamp = |cv: i32, v: i32, n: i32| {
        if 0x40 < cv && cv < n.wrapping_sub(0x40) {
            if v < 0 { 0x40 } else if n <= v { n.wrapping_sub(0x40) } else { v }
        } else {
            v
        }
    };
    let mut p = (clamp(x.c.0, x.c.0.wrapping_add(d.0), w), clamp(x.c.1, x.c.1.wrapping_add(d.1), h));
    let ks = kill_switch(c, KS_MIN_RANGE)?;
    let (mut pen, mut code) = (0i64, 0);
    if ground(c, mov)? {
        let mw = c.map_size()?.0 as i64;
        let v = subtile_cost(c, p.0 >> 8, p.1 >> 8)?;
        if v == INF {
            return Ok(1);
        }
        if v >= 1 {
            (code, pen) = (2, mw << 1);
        }
        if !passable(c, p.0 >> 8, p.1 >> 8)? {
            let Some(q) = walk_to_passable(c, p, x.c, 0x200)? else { return Ok(1) };
            c.set_i32(mov, 0x148, q.0, "mov+0x148")?;
            c.set_i32(mov, 0x14c, q.1, "mov+0x14c")?;
            p = q;
            let v = subtile_cost(c, p.0 >> 8, p.1 >> 8)?;
            if v == INF {
                return Ok(1);
            }
            if v > 0 {
                (code, pen) = (2, mw << 1);
            }
        }
        if special_mode(c, level)? {
            return missing("unsupported special-mode region test");
        }
        if let Some((a, b)) = owner_rooms(c, x, p)? {
            if a.1 != b.1 {
                return Ok(1);
            }
            if ks < 1 && a.0 != b.0 {
                pen += 0x10;
            }
        }
    }
    pen += multi_and_leash(c, x, p, arc)?;
    let (mut ex, mut ey) = (x.unit.0.wrapping_sub(p.0), x.unit.1.wrapping_sub(p.1));
    let mask = c.i32(mov, 0x15c, "mov+0x15c noise mask")?;
    if mask > 0 {
        let seed = if movement_getter(c, x.t)? == 0 {
            p.1.wrapping_add(p.0.wrapping_mul(0x6400))
        } else {
            x.c.0.wrapping_add(x.c.1).wrapping_sub(p.1.wrapping_add(p.0))
        };
        let (ax, ay) = (ex.wrapping_abs(), ey.wrapping_abs());
        let mut nx = (mask as u32 & stateless_hash(c, owner, seed.wrapping_add(1))?) as i32 * 0x100;
        let mut ny = (mask as u32 & stateless_hash(c, owner, seed)?) as i32 * 0x100;
        if c.global_u8(G_TIGHTER)? != 0 {
            let full = mask << 8;
            if ax < nx {
                nx = if full != 0 { nx.wrapping_mul(ax) / full } else { 0 };
            }
            if ay < ny {
                ny = if full != 0 { ny.wrapping_mul(ay) / full } else { 0 };
            }
        }
        (ex, ey) = (nx.wrapping_add(ax), ny.wrapping_add(ay));
    }
    let mut d2 = ey.wrapping_mul(ey) as u32 as i64 + ex as i64 * ex as i64;
    if ground(c, mov)? && ks > 0 {
        match wall_penalty(c, x, p, d2, ks)? {
            None => return Ok(code),
            Some(0) => {}
            Some(pp) => {
                let p2 = (pp << 1) as u32 as i64;
                pen += p2;
                d2 = d2.wrapping_add(p2.wrapping_mul(octile(ex, ey) as i64).wrapping_mul(0x200));
            }
        }
    }
    let s = (d2 as u64).wrapping_add(((pen * 0x100) as u64).wrapping_mul((pen * 0x100) as u64));
    let s = if s > 0x7fff_ffff_ffff_fffe { i64::MAX } else { s as i64 };
    if s < c.read(mov + 0x140, 8, "mov+0x140 best score")? as i64 {
        c.write(mov + 0x140, 8, s as u64, "mov+0x140 best score")?;
        c.set_i32(mov, 0x138, p.0, "mov+0x138 goal")?;
        c.set_i32(mov, 0x13c, p.1, "mov+0x13c goal")?;
    }
    Ok(code)
}

/// The multiple building bonus and the leash to the master. Both apply only while there is a target.
fn multi_and_leash(c: &mut impl AstarCalls, x: &Ctx, p: (i32, i32), arc: bool) -> R<i64> {
    let combat = combat_getter(c, x.owner)?;
    let multi = c.u8(combat, 0x293, "combat+0x293 AttackMultipleBuildings")? != 0;
    let tgt = c.ptr(combat, 0x28, "combat+0x28 target")?;
    if tgt == 0 {
        return Ok(0);
    }
    let mut pen = 0i64;
    if multi && c.get_type(tgt)? == 0 {
        if c.global_u8(G_PREFERS_4)? != 0 {
            let n = amb_count(c, combat, p)?;
            pen += (4 - n).clamp(0, 3) as i64 * 0xf;
        } else if arc || amb_count(c, combat, p)? < 2 {
            pen += 0x14;
        }
    }
    let master = c.ptr(combat, 0x498, "combat+0x498 master")?;
    if master != 0 {
        let rr = c.i32(combat, 0x32c, "combat+0x32c leash")?.max(0x200);
        let (dx, dy) = (p.0.wrapping_sub(x_of(c, master)?.0), p.1.wrapping_sub(x_of(c, master)?.1));
        let d = dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) as u32;
        let r2 = rr.wrapping_mul(rr) as u32;
        if r2 < d {
            let q = r2 / 20;
            pen += if q != 0 { (d / q) as i64 } else { 0 };
        }
    }
    Ok(pen)
}

/// Counts distinct living non-wall buildings in the square `p` ± `R`.
fn amb_count(c: &mut impl AstarCalls, combat: Ptr, p: (i32, i32)) -> R<i32> {
    let r = attack_range(c, combat, Some(0), false)?;
    let (w, h) = c.map_size()?;
    let mut seen: Vec<Ptr> = Vec::new();
    for tx in (p.0 - r) >> 9..=(p.0 + r) >> 9 {
        for ty in (p.1 - r) >> 9..=(p.1 + r) >> 9 {
            if w <= tx || (tx | ty) < 0 || ty >= h {
                continue;
            }
            for o in c.tile_objects(tx, ty)? {
                if c.get_type(o)? != 0 || !hp_0_test(c, o)? || is_wall(c, o)? || seen.contains(&o) || inset(c, o)? > 1 {
                    continue;
                }
                seen.push(o);
            }
        }
    }
    Ok(seen.len() as i32)
}

fn x_of(c: &mut impl AstarCalls, o: Ptr) -> R<(i32, i32)> {
    Ok((x(c, o)?, y(c, o)?))
}

/// The wall penalty P: BLOCKED across +4 rooms, else MAYBE for a long-range point behind walls; None prunes.
fn wall_penalty(c: &mut impl AstarCalls, x: &Ctx, p: (i32, i32), d2: i64, ks: i32) -> R<Option<i32>> {
    let blocked = c.global_i32(G_BLOCKED)?;
    if blocked < 1 || c.i32(x.mov, 0x160, "mov+0x160 jump spell ms")? > jump_limit(c)? {
        return Ok(Some(0));
    }
    let Some((a, b)) = owner_rooms(c, x, p)? else { return Ok(Some(0)) };
    if a.0 != b.0 {
        return Ok(Some(blocked));
    }
    let maybe = c.global_i32(G_MAYBE)?;
    if x.r < ks || maybe < 1 {
        return Ok(Some(0));
    }
    if c.read(x.mov + 0x140, 8, "mov+0x140 best score")? as i64 <= d2 {
        return Ok(None);
    }
    let hero = is_hero(c, x.owner)?;
    if hero && c.u8(x.mov, 0x1a2, "mov+0x1a2 AvoidNoise")? != 0 && c.global_u8(G_HEAT)? != 0 {
        if x.heat.borrow().is_none() {
            let h = heat_map::build(c, x)?;
            *x.heat.borrow_mut() = Some(h);
        }
        let v = heat_map::lookup(x.heat.borrow().as_ref().unwrap(), p.0, p.1, maybe);
        return Ok(Some(if v < 1 { 0 } else { v }));
    }
    let u = x.unit;
    let cd = len2_wrap(u.0.wrapping_sub(x.c.0), u.1.wrapping_sub(x.c.1));
    if x.r.wrapping_mul(x.r).wrapping_mul(9) <= cd && !hero {
        return Ok(Some(0));
    }
    let behind = hits(c, u, p)? && u.0 != p.0 && u.1 != p.1
        && (hits(c, u, (p.0, u.1))? || hits(c, (p.0, u.1), p)?)
        && (hits(c, u, (u.0, p.1))? || hits(c, (u.0, p.1), p)?);
    Ok(Some(if behind { maybe } else { 0 }))
}

fn len2_wrap(dx: i32, dy: i32) -> i32 {
    dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy))
}

pub fn len_sq(v: (i32, i32)) -> i32 {
    len2(v.0, v.1)
}
