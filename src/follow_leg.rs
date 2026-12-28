//! Movement of followers and patrols: rest at the end of a path, choose the next waypoint and walk there.
use super::gather_key::len2;
use super::idle_walk::{FirstUse, logic_rand, rng_state};
use super::mem::{Ptr, R, missing};
use super::mover::{atan2deg, clear_path, speed};
use super::path_plan::{PlanCalls, pathfinder, rehide_arm, straight_path};
use super::step::hash;
use super::target_tests::is_hero;
use super::vt;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Waypoints {
    Comp10,
    Comp23,
    /// A follow object of type 10: its +0x150.
    Object,
}

fn comp(c: &mut impl PlanCalls, obj: Ptr, off: u64, bit: u32) -> R<Ptr> {
    let p = c.ptr(obj, off, "obj component")?;
    Ok(if p != 0 && (c.i32(obj, 0x34, "obj+0x34 component mask")? as u32) >> bit & 1 != 0 { p } else { 0 })
}

/// The list the follow object gives (the last that applies wins), None when it has none (the leg returns).
pub fn follow_source(c: &mut impl PlanCalls, follow: Ptr) -> R<Option<Waypoints>> {
    if c.get_type(follow)? == 10 {
        return Ok(Some(Waypoints::Object));
    }
    if comp(c, follow, 0xf0, 23)? != 0 {
        return Ok(Some(Waypoints::Comp23));
    }
    Ok((comp(c, follow, 0x88, 10)? != 0).then_some(Waypoints::Comp10))
}

fn goal_d2(c: &mut impl PlanCalls, mov: Ptr) -> R<i32> {
    if c.i32(mov, 0x9c, "mov+0x9c path count")? < 1 {
        return Ok(0);
    }
    let g = c.path_node(mov, 0)?;
    let p = (c.i32(mov, 0x70, "mov+0x70 position")?, c.i32(mov, 0x74, "mov+0x74 position")?);
    Ok(len2(g.0.wrapping_sub(p.0), g.1.wrapping_sub(p.1)))
}

/// Index of the point nearest `to` (first on ties).
fn nearest(list: &[(i32, i32)], to: (i32, i32)) -> i32 {
    let mut best: (i32, i32) = (-1, -1);
    for (i, p) in list.iter().enumerate() {
        let d = len2(p.0.wrapping_sub(to.0), p.1.wrapping_sub(to.1));
        if best.1 < 0 || best.1 > d {
            best = (i as i32, d);
        }
    }
    best.0
}

pub fn follow_leg(c: &mut impl PlanCalls, mov: Ptr) -> R<()> {
    let follow = c.ptr(mov, 0x168, "mov+0x168 follow")?;
    if c.u8(mov, 0x19d, "mov+0x19d follower")? == 0 || follow == 0 {
        return Ok(());
    }
    let Some(src) = c.follow_source(mov, follow)? else {
        return Ok(());
    };
    let owner = c.ptr(mov, 8, "mov+0x8 owner")?;
    if c.u8(mov, 0x19c, "mov+0x19c on blocked")? == 0 && goal_d2(c, mov)? < 0x10000 {
        clear_path(c, mov)?;
        if c.u8(mov, 0x19e, "mov+0x19e alert")? != 0 {
            let to = (c.i32(mov, 0x188, "mov+0x188 alert point")?, c.i32(mov, 0x18c, "mov+0x18c alert point")?);
            let v = (to.0.wrapping_sub(vt::x(c, owner)?), to.1.wrapping_sub(vt::y(c, owner)?));
            c.set_i32(mov, 0x6c, atan2deg(v), "mov+0x6c heading")?;
            // +0x19f only drives a listener call (owner +0x10 vt+0x140)
            if c.u8(mov, 0x19f, "mov+0x19f")? != 0 {
                c.write(mov + 0x19f, 1, 0, "mov+0x19f")?;
            }
        }
        let n = c.i32(mov, 0x158, "mov+0x158 rest clock")?;
        c.set_i32(mov, 0x158, n.wrapping_add(0x40), "mov+0x158 rest clock")?;
    }
    if c.i32(mov, 0x158, "mov+0x158 rest clock")? < 0x7d1 {
        return Ok(());
    }
    c.set_i32(mov, 0x158, 0, "mov+0x158 rest clock")?;
    let hero = is_hero(c, owner)?;
    if !hero {
        let v = speed(c, mov)?.wrapping_mul(30).clamp(100, 900);
        let x = c.i32(owner, 0x20, "char+0x20 x")?;
        let h = hash(c, owner, x)? & 0xff;
        c.set_i32(mov, 0x158, v + h - 100, "mov+0x158 rest clock")?;
    }
    let list = c.waypoint_list(mov, follow, src)?;    let n = list.len() as i32;
    let start = if c.u8(mov, 0x19e, "mov+0x19e alert")? == 0 {
        if !hero {
            let mut s = rng_state(c, mov, FirstUse::Waypoint)?;
            let r = logic_rand(&mut s, n);
            c.set_move_rng(mov, s)?;
            r
        } else if n < 1 {
            return Ok(());
        } else {
            let p = (c.i32(owner, 0x20, "char+0x20 x")?, c.i32(owner, 0x24, "char+0x24 y")?);
            nearest(&list, p) + 1
        }
    } else {
        if n < 1 {
            return Ok(());
        }
        nearest(&list, (c.i32(mov, 0x188, "mov+0x188 alert point")?, c.i32(mov, 0x18c, "mov+0x18c alert point")?))
    };
    let start = if start < 0 { n - 1 } else { start };
    let start = if start >= n { 0 } else { start };
    let cur = c.i32(mov, 0x164, "mov+0x164 waypoint")?;
    let at = (c.i32(owner, 0x20, "char+0x20 x")?, c.i32(owner, 0x24, "char+0x24 y")?);
    for j in 0..n {
        let k = (start + j) % n;
        let p = list[k as usize];
        if k != cur && len2(at.0.wrapping_sub(p.0), at.1.wrapping_sub(p.1)) > 0x10000 {
            c.set_i32(mov, 0x164, k, "mov+0x164 waypoint")?;
            return walk_to(c, mov, p);
        }
    }
    Ok(())
}

/// Flyers, underground and no-clip units walk straight. Others use the pathfinder.
pub fn walk_to(c: &mut impl PlanCalls, mov: Ptr, to: (i32, i32)) -> R<()> {
    let free = c.u8(mov, 0x199, "mov+0x199 flying")? != 0 || c.u8(mov, 0x198, "mov+0x198 underground")? != 0
        || c.u8(mov, 0x19a, "mov+0x19a no-clip")? != 0;
    let nodes = if free {
        straight_path(c, mov, to)?
    } else if c.u8(mov, 0x1a1, "mov+0x1a1 straight order")? != 0 {
        return missing("unsupported siege mover in a move step");
    } else {
        pathfinder(c, mov, to)?
    };
    rehide_arm(c, mov, &nodes)
}
