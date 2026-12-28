//! Path setup for a moving unit: straight and pathfound paths, their length and heading, and walking to a given point.
use super::ability::immunity_check;
use super::combat_tick::frozen;
use super::follow_leg::Waypoints;
use super::gather_key::len2;
use super::mem::{Mem, Ptr, R, missing};
use super::mover::{MoveCalls, atan2deg, length};
use super::object::{combat_getter, modifier_lookup};
use super::step::hash;
use super::stuck_rescue::path_rescue;

/// `pricing` marks a plan made only to price a candidate target, and no path counts as clear while it is set.
pub fn plan_head(c: &mut impl Mem, mov: Ptr, pricing: bool) -> R<()> {
    c.write(mov + 0x1a4, 1, pricing as u64, "mov+0x1a4 pricing plan")?;
    c.write(mov + 0x19b, 1, 1, "mov+0x19b chasing")?;
    c.write(mov + 0x19d, 2, 0, "mov+0x19d follower flags")
}

pub trait PlanCalls: MoveCalls {
    /// The A* path to the goal, stored from the goal (index 0) back to the next node.
    fn path_answer(&mut self, mov: Ptr, goal: (i32, i32), exact: bool) -> R<Vec<(i32, i32)>>;
    /// Returns true when it set the goal.
    fn goal_answer(&mut self, mov: Ptr, target: Ptr, reach: i32) -> R<bool>;
    /// The A* result's wall count (+0xcc).
    fn path_walls(&mut self, mov: Ptr) -> R<i32>;
    /// Appends `wall` (0 included) to the path's wall list with distance 0.
    fn add_wall(&mut self, mov: Ptr, wall: Ptr) -> R<()>;
    /// Updates the path's wall list after `cut` of the path length was dropped.
    fn cut_walls(&mut self, mov: Ptr, cut: i32) -> R<()>;
    /// The last wall on the path, 0 for none.
    fn last_wall(&mut self, mov: Ptr) -> R<Ptr>;
    fn wall_retarget(&mut self, combat: Ptr, wall: Ptr) -> R<()>;
    fn follow_source(&mut self, mov: Ptr, follow: Ptr) -> R<Option<Waypoints>>;
    fn waypoint_list(&mut self, mov: Ptr, follow: Ptr, src: Waypoints) -> R<Vec<(i32, i32)>>;
    /// The state word of the movement's LogicRandom [+0x190] (heap), None when no state is known.
    fn move_rng(&mut self, mov: Ptr) -> R<Option<u32>>;
    /// The LogicRandom state after a draw (heap, not a word of the image).
    fn set_move_rng(&mut self, mov: Ptr, s: u32) -> R<()>;
    /// The level sub-step as the current frame's passes see it, which is before it advances.
    fn frame_sub_step(&mut self, level: Ptr) -> R<i32>;
    /// Passability as the map stood at load, with every building placed.
    fn load_passable(&mut self, sx: i32, sy: i32) -> R<bool>;
    /// A siege machine set to self-destruct on reaching its target dies here.
    fn siege_crash(&mut self, hp: Ptr) -> R<()>;
    /// The buildings of the owner's side, in list order.
    fn side_buildings(&mut self, owner: Ptr) -> R<Vec<Ptr>>;
}

pub(super) fn pos(c: &mut impl MoveCalls, mov: Ptr) -> R<(i32, i32)> {
    Ok((c.i32(mov, 0x70, "mov+0x70 position")?, c.i32(mov, 0x74, "mov+0x74 position")?))
}

fn set_pair(c: &mut impl MoveCalls, mov: Ptr, off: u64, v: (i32, i32), what: &str) -> R<()> {
    c.set_i32(mov, off, v.0, what)?;
    c.set_i32(mov, off + 4, v.1, what)
}

fn sub(a: (i32, i32), b: (i32, i32)) -> (i32, i32) {
    (a.0.wrapping_sub(b.0), a.1.wrapping_sub(b.1))
}

fn reset(c: &mut impl MoveCalls, mov: Ptr) -> R<()> {
    for (off, what) in [(0xcc, "mov+0xcc wall count"), (0xdc, "mov+0xdc wall distance count"), (0x9c, "mov+0x9c path count"),
                        (0xa8, "mov+0xa8 path left"), (0x114, "mov+0x114 path length at plan"),
                        (0xb4, "mov+0xb4 segment length"), (0xb8, "mov+0xb8 progress")] {
        c.set_i32(mov, off, 0, what)?;
    }
    c.write(mov + 0x68, 1, 0, "mov+0x68")?;
    c.write(mov + 0x131, 1, 0, "mov+0x131")
}

fn tail(c: &mut impl MoveCalls, mov: Ptr, nodes: &[(i32, i32)]) -> R<()> {
    c.lay_path(mov, nodes)?;
    let n = nodes.len();
    c.set_i32(mov, 0x9c, n as i32, "mov+0x9c path count")?;
    if n == 0 {
        return c.set_i32(mov, 0x114, 0, "mov+0x114 path length at plan");
    }
    let p = pos(c, mov)?;
    let first = length(sub(nodes[n - 1], p));
    c.set_i32(mov, 0xb4, first, "mov+0xb4 segment length")?;
    set_pair(c, mov, 0xac, p, "mov+0xac segment start")?;
    let total = nodes.windows(2).fold(first, |s, w| s.wrapping_add(length(sub(w[1], w[0]))));
    c.set_i32(mov, 0xa8, total, "mov+0xa8 path left")?;
    c.set_i32(mov, 0x114, total, "mov+0x114 path length at plan")?;
    let v = sub(nodes[n - 1], p);
    set_pair(c, mov, 0x78, v, "mov+0x78 segment vector")?;
    if v != (0, 0) {
        c.set_i32(mov, 0x6c, atan2deg(v), "mov+0x6c heading")?;
    }
    Ok(())
}

/// A one-node path to the goal, or none when already there.
pub fn straight_path(c: &mut impl MoveCalls, mov: Ptr, goal: (i32, i32)) -> R<Vec<(i32, i32)>> {
    reset(c, mov)?;
    if pos(c, mov)? == goal {
        return Ok(Vec::new());
    }
    set_pair(c, mov, 0x88, goal, "mov+0x88 path goal")?;
    let nodes = vec![goal];
    tail(c, mov, &nodes)?;
    Ok(nodes)
}

pub fn pathfinder(c: &mut impl PlanCalls, mov: Ptr, goal: (i32, i32)) -> R<Vec<(i32, i32)>> {
    pathfinder_flags(c, mov, goal, true)
}

/// Without `exact` the first node is the goal tile's subtile rather than the goal.
pub fn pathfinder_flags(c: &mut impl PlanCalls, mov: Ptr, goal: (i32, i32), exact: bool) -> R<Vec<(i32, i32)>> {
    reset(c, mov)?;
    let pm = c.ptr(mov, 0x18, "mov+0x18 P owner")?;
    if pm != 0 {
        let owner = c.ptr(pm, 8, "mov+0x8 owner")?;
        if frozen(c, owner)? {
            return Ok(Vec::new());
        }
    }
    if c.i32(mov, 0xa0, "mov+0xa0 base speed")? == 0 {
        return Ok(Vec::new());
    }
    let nodes = c.path_answer(mov, goal, exact)?;
    // A found path starts with the goal itself.
    if exact && nodes.first().is_some_and(|&g| g != goal) {
        return missing("A* answer: the path at t + 1 leads to another goal");
    }
    if nodes.is_empty() && pm != 0 {
        let p = pos(c, mov)?;
        if !c.passable(mov, p.0.clamp(0, 0x63ff) >> 8, p.1.clamp(0, 0x63ff) >> 8)? {
            path_rescue(c, mov, pm)?;
        }
    }
    tail(c, mov, &nodes)?;
    // A path without walls has nothing to shortcut.
    if c.u8(mov, 0x66, "mov+0x66 wall shortcut")? != 0 && c.path_walls(mov)? != 0 {
    }
    Ok(nodes)
}

/// Arms an underground unit to hide again after a plan.
pub fn rehide_arm(c: &mut impl PlanCalls, mov: Ptr, nodes: &[(i32, i32)]) -> R<()> {
    if c.u8(mov, 0x198, "mov+0x198 underground")? == 0 {
        return Ok(());
    }
    let owner = c.ptr(mov, 8, "mov+0x8 owner")?;
    let combat = combat_getter(c, owner)?;
    if c.u8(combat, 0x27c, "combat+0x27c surfaced")? != 0 || c.u8(mov, 0x1a5, "mov+0x1a5 activation pending")? != 0 {
        return Ok(());
    }
    let data = c.ptr(owner, 0x18, "obj+0x18 data")?;
    let thr = c.def_word(data, 0x294, "CharacterData +0x294 UndergroundThreshold")? as i32;
    let d2 = match nodes.first() {
        Some(&g) => {
            let p = pos(c, mov)?;
            len2(g.0.wrapping_sub(p.0), g.1.wrapping_sub(p.1))
        }
        None => 0,
    };
    if d2 < thr.wrapping_mul(thr) {
        return missing("unsupported fine line of sight");
    }
    c.write(mov + 0x1a5, 1, 1, "mov+0x1a5 activation pending")?;
    let base = c.global_i32(0x3e4)?;
    let spread = c.global_i32(0x3e8)?;
    let h = hash(c, owner, 0)?;
    let r = if spread != 0 { h % spread } else { h };
    c.set_i32(mov, 0x1a8, r.wrapping_add(base), "mov+0x1a8 activation countdown")
}

/// Walks to a point, as after a leap, a group re-walk or an override start.
pub fn path_walk(c: &mut impl PlanCalls, mov: Ptr, to: (i32, i32), over: bool) -> R<()> {
    let owner = c.ptr(mov, 8, "mov+0x8 owner")?;
    let mods = modifier_lookup(c, owner)?;
    if mods != 0 && immunity_check(c, mods, 0x3d)? {
        return Ok(());
    }
    c.write(mov + 0x19b, 1, 1, "mov+0x19b chasing")?;
    c.write(mov + 0x1a3, 1, over as u64, "mov+0x1a3 override walk")?;
    c.write(mov + 0x19d, 2, 0, "mov+0x19d follower flags")?;
    let free = c.u8(mov, 0x199, "mov+0x199 flying")? != 0 || c.u8(mov, 0x198, "mov+0x198 underground")? != 0
        || c.u8(mov, 0x19a, "mov+0x19a no-clip")? != 0;
    let nodes = if free {
        straight_path(c, mov, to)?
    } else if c.u8(mov, 0x1a1, "mov+0x1a1 straight order")? != 0 {
        super::siege_mover::siege_mover(c, mov, to)?
    } else {
        if !c.passable(mov, to.0 >> 8, to.1 >> 8)? {
            return missing("unsupported snap to a passable subtile");
        }
        pathfinder(c, mov, to)?
    };
    rehide_arm(c, mov, &nodes)?;
    c.set_i32(mov, 0x150, 0, "mov+0x150 repath delay")
}
