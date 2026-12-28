//! What it costs a unit to choose a target: the remaining path length to it, plus penalties for walls and for having no
//! goal, or infinity when the target is refused.
use super::ability::immunity_check;
use super::astar::{AstarCalls, INF, passable, pathfind, seg_len};
use super::mem::{Mem, Ptr, R, missing};
use super::path_plan::plan_head;
use super::object::{combat_getter, hitpoint_getter, modifier_lookup, movement_getter};
use super::range::attack_range;
use super::stuck_rescue::path_rescue;
use super::target_tests::{is_hero, prefers_heroes};
use super::vt::box_point;

pub trait PriceCalls: AstarCalls {
    /// None means there is no goal, and the path is cleared.
    fn plan_goal(&mut self, mov: Ptr, cand: Ptr) -> R<Option<(i32, i32)>>;
}

/// The movement words the price reads after the plan.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Priced {
    pub price: i32,
    /// The words below were written (false: INF before the prune; a refused hero target returns before the plan).
    pub planned: bool,
    /// mov +0x154: wall count after the prune.
    pub walls: i32,
    /// mov +0x138 / +0x13c.
    pub goal: (i32, i32),
    /// mov +0xa8 / +0xb8.
    pub length: i32,
    pub progress: i32,
}

/// A planned path: nodes (goal first), walls with their distances, length and a no-goal flag.
struct Laid {
    nodes: Vec<(i32, i32)>,
    walls: Vec<(Ptr, i32)>,
    length: i32,
    no_goal: bool,
}

fn pos(c: &mut impl PriceCalls, mov: Ptr) -> R<(i32, i32)> {
    Ok((c.i32(mov, 0x70, "mov+0x70 position")?, c.i32(mov, 0x74, "mov+0x74 position")?))
}

/// Flyers, burrowers and no-clip units get the straight path.
fn plan(c: &mut impl PriceCalls, mov: Ptr, cand: Ptr) -> R<(Laid, (i32, i32))> {
    if keeps_path(c, mov)? {
        return missing("unsupported ability property=0x3d that keeps the previous path");
    }
    plan_head(c, mov, true)?;
    let Some(g) = c.plan_goal(mov, cand)? else {
        let old = (c.i32(mov, 0x138, "mov+0x138 goal")?, c.i32(mov, 0x13c, "mov+0x13c goal")?);
        return Ok((Laid { nodes: vec![], walls: vec![], length: 0, no_goal: true }, old));
    };
    let free = c.u8(mov, 0x199, "mov+0x199 flying")? != 0 || c.u8(mov, 0x198, "mov+0x198 underground")? != 0
        || c.u8(mov, 0x19a, "mov+0x19a no-clip")? != 0;
    if free {
        let p = pos(c, mov)?;
        let nodes = if p == g { vec![] } else { vec![g] };
        let length = if p == g { 0 } else { seg_len(p, g) };
        return Ok((Laid { nodes, walls: vec![], length, no_goal: false }, g));
    }
    if c.u8(mov, 0x1a1, "mov+0x1a1 straight order")? != 0 {
        return missing("unsupported siege mover");
    }
    let out = pathfind(c, mov, g, 1)?;
    if out.stuck {
        let pm = c.ptr(mov, 0x18, "mov+0x18 P owner")?;
        path_rescue(c, mov, pm)?;
    }
    Ok((Laid { nodes: out.nodes, walls: out.walls, length: out.length, no_goal: false }, g))
}

/// Squared distance, saturating at `i32::MAX`.
pub(crate) fn d2(a: (i32, i32), b: (i32, i32)) -> i32 {
    let (dx, dy) = (b.0.wrapping_sub(a.0), b.1.wrapping_sub(a.1));
    if !(-46340..=46340).contains(&dx) || !(-46340..=46340).contains(&dy) {
        return INF;
    }
    let (x2, y2) = (dx * dx, dy * dy);
    if y2 < (x2 ^ INF) { x2 + y2 } else { INF }
}

/// Drops nodes [0, i), re-measures from the position and, when the global setting asks, drops the walls in the cut
/// part.
fn path_cut(c: &mut impl PriceCalls, mov: Ptr, laid: &mut Laid, i: usize) -> R<()> {
    let old = laid.length;
    laid.nodes.drain(..i.min(laid.nodes.len()));
    laid.length = match laid.nodes.last() {
        Some(&next) => {
            let rest = laid.nodes.windows(2).fold(0i32, |s, w| s.wrapping_add(seg_len(w[0], w[1])));
            seg_len(pos(c, mov)?, next).wrapping_add(rest)
        }
        None => 0,
    };
    if c.global_u8(0x5a7)? == 0 {
        return Ok(());
    }
    laid.walls = cut_walls(&laid.walls, old.wrapping_sub(laid.length));
    Ok(())
}

/// Keeps the walls from the first whose distance is at least `cut`, reducing each distance by `cut`.
pub fn cut_walls(walls: &[(Ptr, i32)], cut: i32) -> Vec<(Ptr, i32)> {
    match walls.iter().position(|w| cut <= w.1) {
        Some(u) => walls[u..].iter().map(|&(o, d)| (o, d.wrapping_sub(cut))).collect(),
        None => vec![],
    }
}

/// The prune (globals +0x5a6): from the next node toward the goal, the first passable node within R − 32 (at least
/// 32; a flyer's explicit order may lower it) of the candidate's box becomes the goal.
fn prune(c: &mut impl PriceCalls, mov: Ptr, cand: Ptr, laid: &mut Laid) -> R<()> {
    if c.global_u8(0x5a6)? == 0 || c.u8(mov, 0x19a, "mov+0x19a no-clip")? != 0 {
        return Ok(());
    }
    let owner = c.ptr(mov, 8, "mov+0x8 owner")?;
    let combat = combat_getter(c, owner)?;
    let r = attack_range(c, combat, Some(0), false)?.wrapping_sub(0x20);
    if c.u8(mov, 0x199, "mov+0x199 flying")? != 0 && c.ptr(mov, 0x178, "mov+0x178 explicit order")? != 0 {
        return missing("unsupported explicit order vt+0x88 (mov+0x178)");
    }
    let r = if r > 0x20 { r } else { 0x20 };
    let r2 = r.wrapping_mul(r);
    for k in (2..=laid.nodes.len()).rev() {
        let n = laid.nodes[k - 1];
        if passable(c, n.0 >> 8, n.1 >> 8)? && d2(box_point(c, n.0, n.1, cand)?, n) <= r2 {
            return path_cut(c, mov, laid, k - 1);
        }
    }
    Ok(())
}

/// A unit with a certain ability keeps its path and nothing is written.
fn keeps_path(c: &mut impl Mem, mov: Ptr) -> R<bool> {
    let owner = c.ptr(mov, 8, "mov+0x8 owner")?;
    let mods = modifier_lookup(c, owner)?;
    Ok(mods != 0 && immunity_check(c, mods, 0x3d)?)
}

/// A ground unit refuses a candidate while standing on a blocked subtile, unless it is a hero the unit prefers.
fn refused(c: &mut impl Mem, mov: Ptr, cand: Ptr) -> R<bool> {
    let cand_mov = movement_getter(c, cand)?;
    let walker = c.u8(mov, 0x199, "mov+0x199 flying")? == 0 && c.u8(mov, 0x198, "mov+0x198 underground")? == 0
        && c.u8(mov, 0x19a, "mov+0x19a no-clip")? == 0;
    if !(walker && cand_mov != 0 && c.u8(cand_mov, 0x19c, "mov+0x19c")? != 0) {
        return Ok(false);
    }
    if !is_hero(c, cand)? {
        return Ok(true);
    }
    let owner = c.ptr(mov, 8, "mov+0x8 owner")?;
    let combat = combat_getter(c, owner)?;
    Ok(!prefers_heroes(c, combat)?)
}

pub fn price(c: &mut impl PriceCalls, mov: Ptr, cand: Ptr) -> R<Priced> {
    let owner = c.ptr(mov, 8, "mov+0x8 owner")?;
    let cand_mov = movement_getter(c, cand)?;
    if refused(c, mov, cand)? {
        return Ok(Priced { price: INF, planned: false, ..Priced::default() });
    }
    let (mut laid, goal) = plan(c, mov, cand)?;
    let out = |laid: &Laid, price: i32| Priced { price, planned: true, walls: laid.walls.len() as i32, goal,
                                                 length: laid.length, progress: 0 };
    if cand_mov == 0 && c.i32(mov, 0x160, "mov+0x160 jump spell ms")? >= 1 && c.u8(mov, 0x19a, "mov+0x19a no-clip")? == 0
        && !passable(c, goal.0 >> 8, goal.1 >> 8)? {
        return Ok(Priced { planned: false, ..out(&laid, INF) });
    }
    prune(c, mov, cand, &mut laid)?;
    let walls = laid.walls.len() as i32;
    let hp = hitpoint_getter(c, owner)?;
    let jump = c.i32(mov, 0x160, "mov+0x160 jump spell ms")?;
    if walls >= 1 && c.i32(hp, 0x14, "hitpoint+0x14 team")? == 1 && jump < 1 {
        return Ok(out(&laid, INF));
    }
    let lim = if c.global_u8(0x89)? == 0 { 0 } else { 10000 };
    let mut wall_term = 0;
    if jump <= lim {
        wall_term = (walls << 12).wrapping_sub(walls << 9);
        if c.get_type(owner)? == 1 {
            let data = c.ptr(owner, 0x18, "obj+0x18 data")?;
            let wmc = c.def_word(data, 0x398, "CharacterData+0x398 WallMovementCost")? as i32;
            if wmc >= 1 {
                wall_term = wmc.wrapping_mul(wall_term) >> 8;
            }
        }
    }
    let no_goal = if laid.no_goal { 0x57800 } else { 0 };
    Ok(out(&laid, laid.length.wrapping_add(no_goal).wrapping_add(wall_term)))
}
