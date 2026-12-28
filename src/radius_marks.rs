//! The Invisibility Spell Tower's only way to get a target: its first pick registers it with every object within attack
//! range, itself included, and it is alerted when a character hits one.
use super::mem::{Mem, Ptr, R};
use super::object::hitpoint_getter;
use super::vt::{x, y};

/// The hitpoints of `team` (the level's team list, in its order) that `combat`'s first pick marks.
pub fn marked(c: &mut impl Mem, combat: Ptr, team: &[Ptr]) -> R<Vec<Ptr>> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let r = c.i32(data, 0xc, "data+0xc AttackRange")?;
    let (cx, cy) = (x(c, owner)?, y(c, owner)?);
    let mut out = Vec::new();
    for &obj in team {
        let hp = hitpoint_getter(c, obj)?;
        if hp == 0 {
            continue;
        }
        let o = c.ptr(hp, 8, "hp+0x8 owner")?;
        let (dx, dy) = (cx.wrapping_sub(x(c, o)?), cy.wrapping_sub(y(c, o)?));
        if (dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) as u32) <= r.wrapping_mul(r) as u32 {
            out.push(hp);
        }
    }
    Ok(out)
}
