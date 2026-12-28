//! Pathfinder entry: picks the wall mode, finds a path and returns it goal first with its wall list and length.
use super::find::find_path;
use super::los::fine_los;
use super::tile::{passable, tile_at};
use super::walls::wall_shortcut;
use super::{AstarCalls, PathOut, Pf, seg_len};
use crate::ability::immunity_check;
use crate::mem::{Ptr, R, missing};
use crate::object::{combat_getter, hitpoint_getter, hp_0_test, modifier_lookup};
use crate::step::is_siege;
use crate::target_tests::is_wall;

/// How walls are priced for this unit: jumpers, defenders, clipping units and the unit's own wall movement cost.
pub fn wall_mode(c: &mut impl AstarCalls, pm: Ptr, owner: Ptr) -> R<i32> {
    let character = c.get_type(owner)? == 1;
    if character {
        let data = c.ptr(owner, 0x18, "obj+0x18 data")?;
        if c.def_word(data, 0x232, "CharacterData+0x232 IsJumper")? != 0 {
            return Ok(0x10);
        }
    }
    let mods = modifier_lookup(c, owner)?;
    if mods != 0 && immunity_check(c, mods, 0xb)? {
        return Ok(0x10);
    }
    let hp = hitpoint_getter(c, owner)?;
    if hp != 0 && c.i32(hp, 0x14, "hitpoint+0x14 team")? == 1 {
        let level = c.ptr(owner, 8, "obj+0x8 level")?;
        return Ok(if c.level_gates(level)? { 0x12 } else { 0x11 });
    }
    if c.u8(pm, 0x19a, "mov+0x19a no-clip")? == 0 {
        let combat = combat_getter(c, owner)?;
        if combat != 0 {
            let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
            if c.u8(data, 0x1a0, "data+0x1a0 ConsumeDebrisOnSummon")? != 0 {
                return Ok(0x13);
            }
        }
    }
    if character {
        let data = c.ptr(owner, 0x18, "obj+0x18 data")?;
        let wmc = c.def_word(data, 0x398, "CharacterData+0x398 WallMovementCost")? as i32;
        if wmc >= 1 {
            return Ok(wmc);
        }
    }
    Ok(0x100)
}

/// The node list and wall list as they are laid.
struct Laid {
    pm: Ptr,
    owner: Ptr,
    out: PathOut,
}

impl Laid {
    /// Path length through the nodes laid so far.
    fn so_far(&self) -> i32 {
        self.out.nodes.windows(2).fold(0, |s, w| s.wrapping_add(seg_len(w[0], w[1])))
    }

    /// Every live wall on the node's tile joins the wall list with the path length before it. Non-sieges skip a wall
    /// they jump.
    fn wall_list(&mut self, c: &mut impl AstarCalls, node: (i32, i32)) -> R<()> {
        if self.pm == 0 || tile_at(c, node.0 >> 9, node.1 >> 9)?.is_none() {
            return Ok(());
        }
        let walker = !is_siege(c, self.owner)?;
        for o in c.tile_objects(node.0 >> 9, node.1 >> 9)? {
            if !is_wall(c, o)? || !hp_0_test(c, o)? {
                continue;
            }
            if walker && c.i32(o, 0x120, "wall+0x120 jumped")? > 0 {
                self.out.jumped_wall = true;
            } else {
                let d = if self.out.nodes.len() < 2 { 0 } else { self.so_far() };
                self.out.walls.push((o, d));
            }
        }
        Ok(())
    }

    fn push(&mut self, c: &mut impl AstarCalls, node: (i32, i32), walls: bool) -> R<()> {
        if walls {
            self.wall_list(c, node)?;
        }
        self.out.nodes.push(node);
        Ok(())
    }
}

fn centre(idx: i32, w2: i32, h2: i32) -> (i32, i32) {
    let y = if w2 != 0 { idx / w2 } else { 0 };
    let y2 = if h2 != 0 { idx / h2 } else { 0 };
    ((idx - y * w2) << 8 | 0x80, y2 << 8 | 0x80)
}

/// Returns the path to `goal` in 1/512 tiles without writing anything. Bit 0 of `flags` keeps the exact goal instead of
/// its subtile corner.
pub fn pathfind(c: &mut impl AstarCalls, mov: Ptr, goal: (i32, i32), flags: u32) -> R<PathOut> {
    let pm = c.ptr(mov, 0x18, "mov+0x18 P owner")?;
    let mut laid = Laid { pm, owner: 0, out: PathOut::default() };
    if pm == 0 {
        if c.i32(mov, 0xa0, "mov+0xa0 base speed")? == 0 {
            return Ok(laid.out);
        }
        return missing("pathfinder run without P+0 (pathfinder [P + 8] keeps its last wall mode)");
    }
    let owner = c.ptr(pm, 8, "mov+0x8 owner")?;
    laid.owner = owner;
    if c.frozen(owner)? || c.i32(mov, 0xa0, "mov+0xa0 base speed")? == 0 {
        return Ok(laid.out);
    }
    let raw = (c.i32(mov, 0x70, "mov+0x70 position")?, c.i32(mov, 0x74, "mov+0x74 position")?);
    let clamp = |v: i32| v.clamp(0, 0x63ff);
    let (s, g) = ((clamp(raw.0), clamp(raw.1)), (clamp(goal.0), clamp(goal.1)));
    let (w, h) = c.map_size()?;
    let mut pf = Pf::new(w, h, c.fine_straight()?);
    pf.priced = true;
    pf.mode = wall_mode(c, pm, owner)?;
    let ssub = (s.0 >> 8, s.1 >> 8);
    let mut gsub = (g.0 >> 8, g.1 >> 8);
    laid.out.start = Some(ssub);
    find_path(c, &mut pf, ssub, &mut gsub, (s.0 & 0xff, s.1 & 0xff), (g.0 & 0xff, g.1 & 0xff), true)?;
    laid.out.goal = Some(gsub);
    let count = pf.list.len();
    if count == 0 {
        laid.out.stuck = !passable(c, ssub.0, ssub.1)?;
    }
    if count != 0 && flags & 1 != 0 {
        laid.push(c, goal, true)?;
    }
    let (w2, h2) = (w * 2, h * 2);
    let s_idx = ssub.1 * w2 + ssub.0;
    let mut g_idx = gsub.1 * w2 + gsub.0;
    if flags & 1 == 0 {
        let y = if w2 != 0 { g_idx / w2 } else { 0 };
        let y2 = if h2 != 0 { g_idx / h2 } else { 0 };
        laid.push(c, ((g_idx - y * w2) << 8, y2 << 8), true)?;
    }
    if count >= 1 && !pf.straight {
        if flags & 1 != 0 {
            let p = pf.parent[g_idx as usize];
            if p != s_idx && p != -1 && !fine_los(c, centre(p, w2, h2), laid.out.nodes[0])? {
                laid.push(c, centre(g_idx, w2, h2), false)?;
            }
        }
        let shortcut = is_siege(c, owner)?;
        let exact = (ssub.0 << 8 | s.0 & 0xff, ssub.1 << 8 | s.1 & 0xff);
        let mut iter = 0u32;
        while g_idx != s_idx && g_idx != -1 {
            g_idx = pf.parent[g_idx as usize];
            if g_idx == s_idx || g_idx == -1 {
                break;
            }
            let node = centre(g_idx, w2, h2);
            laid.push(c, node, true)?;
            if shortcut && exact != node && fine_los(c, exact, node)? {
                laid.push(c, exact, false)?;
                break;
            }
            if iter > 999_999 {
                break;
            }
            iter += 1;
        }
    }
    tail(c, mov, raw, laid)
}

/// Measures from the unit's exact position along the nodes to the goal.
fn tail(c: &mut impl AstarCalls, mov: Ptr, start: (i32, i32), laid: Laid) -> R<PathOut> {
    let mut out = laid.out;
    let Some(&next) = out.nodes.last() else { return Ok(out) };
    let rest = out.nodes.windows(2).fold(0i32, |s, w| s.wrapping_add(seg_len(w[0], w[1])));
    out.length = seg_len(start, next).wrapping_add(rest);
    if c.u8(mov, 0x66, "mov+0x66 wall shortcut")? != 0 {
        wall_shortcut(c, laid.pm, laid.owner, &out.nodes, &mut out.walls)?;
    }
    out.found = true;
    Ok(out)
}
