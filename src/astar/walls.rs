//! Trims walls the path does not really need from its wall list.
use super::AstarCalls;
use super::tile::tile_at;
use crate::mem::{Ptr, R};
use crate::object::hp_0_test;
use crate::step::is_siege;
use crate::target_tests::is_wall;

/// Whether a jump spell is affecting the unit.
fn jump_spell_on(c: &mut impl AstarCalls, mov: Ptr) -> R<bool> {
    let lim = if c.global_u8(0x89)? == 0 { 0 } else { 10000 };
    Ok(c.i32(mov, 0x160, "mov+0x160 jump spell ms")? > lim)
}

pub(crate) fn tile_wall(c: &mut impl AstarCalls, tx: i32, ty: i32) -> R<Ptr> {
    for o in c.tile_objects(tx, ty)? {
        if is_wall(c, o)? {
            return Ok(o);
        }
    }
    Ok(0)
}

/// Drops a listed wall met again after a node holding another live wall. Only for walking units outside a jump spell.
pub(super) fn wall_shortcut(c: &mut impl AstarCalls, pm: Ptr, owner: Ptr, nodes: &[(i32, i32)], walls: &mut Vec<(Ptr, i32)>) -> R<()> {
    if walls.is_empty() || is_siege(c, owner)? || jump_spell_on(c, pm)? {
        return Ok(());
    }
    let mut j = walls.len() - 1;
    let mut other = false;
    for k in (1..nodes.len()).rev() {
        let (x, y) = (nodes[k].0 >> 9, nodes[k].1 >> 9);
        if tile_at(c, x, y)?.is_none() {
            continue;
        }
        let w = tile_wall(c, x, y)?;
        if w == 0 || !hp_0_test(c, w)? {
            other = false;
            continue;
        }
        if w != walls[j].0 {
            other = true;
            continue;
        }
        if other {
            walls.remove(j);
        }
        if j == 0 {
            return Ok(());
        }
        j -= 1;
    }
    Ok(())
}
