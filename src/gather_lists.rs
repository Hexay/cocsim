//! Rebuilds the candidate lists and tile lookups of a target gather from the objects present.
use super::mem::{Mem, Ptr, R, missing};
use super::object::{hitpoint_getter, hp_0_test};
use super::memory::Memory;
use super::target_tests::is_wall;
use super::vt::{height, inset, width};

/// Not a game data column: whether the first or alternate projectile pulls its target.
const DATA_PROJ_PULL: u64 = 0x10000;

/// `emulated_team` with the dead: whoever keeps hit words apart from the image tests life itself.
pub(crate) fn team_members(m: &mut Memory, combat: Ptr, same: bool) -> R<Vec<Ptr>> {
    let owner = m.ptr(combat, 8, "combat+0x8 owner")?;
    let own_hp = hitpoint_getter(m, owner)?;
    let team = if own_hp == 0 { -1 } else { m.i32(own_hp, 0x14, "hitpoint+0x14 team")? };
    if let Some(r) = m.img.roster(m) {
        return Ok(r.members.iter().filter(|e| (e.team == team) == same).map(|e| e.obj).collect());
    }
    let mut objs: Vec<((bool, u64), Ptr)> = Vec::new();
    for (&o, _) in m.img.objs.of_pools(&[0, 3]) {
        let hp = hitpoint_getter(m, o)?;
        if hp == 0 || (m.i32(hp, 0x14, "hitpoint+0x14 team")? == team) != same {
            continue;
        }
        let ch = m.img.objs[&o].pool == 0;
        objs.push(((ch, if ch { m.gid(o).unwrap_or(u32::MAX) as u64 } else { hp }), o));
    }
    objs.sort();
    Ok(objs.into_iter().map(|(_, o)| o).collect())
}

/// For a unit that consumes debris, the candidates are destroyed enemy buildings, walls excluded, with debris left.
pub(crate) fn emulated_debris(m: &mut Memory, combat: Ptr) -> R<Vec<Ptr>> {
    let owner = m.ptr(combat, 8, "combat+0x8 owner")?;
    let own_hp = hitpoint_getter(m, owner)?;
    let team = if own_hp == 0 { -1 } else { m.i32(own_hp, 0x14, "hitpoint+0x14 team")? };
    let mut objs: Vec<(u64, Ptr)> = Vec::new();
    for &o in m.img.objs.pool(3).iter() {
        let hp = hitpoint_getter(m, o)?;
        if hp == 0 || m.i32(hp, 0x14, "hitpoint+0x14 team")? == team || hp_0_test(m, o)? || is_wall(m, o)?
            || m.u8(o, 0x241, "building+0x241 consumed")? != 0 {
            continue;
        }
        objs.push((hp, o));
    }
    objs.sort();
    Ok(objs.into_iter().map(|(_, o)| o).collect())
}

/// Assumed: a tile is blocked when one live building's blocked box covers all of it.
pub(crate) fn emulated_blocked_tile(m: &mut Memory, tx: i32, ty: i32) -> R<Ptr> {
    for &b in m.img.objs.pool(3).iter() {
        // An object without a position is not a building on the map.
        let (Ok(x0), Ok(y0)) = (m.i32(b, 0x20, "obj+0x20 x"), m.i32(b, 0x24, "obj+0x24 y")) else { continue };
        let (w, h) = (width(m, b)?, height(m, b)?);
        let (ix, iy) = (tx * 512 - x0, ty * 512 - y0);
        if !(0..w * 512).contains(&ix) || !(0..h * 512).contains(&iy) || !hp_0_test(m, b)? {
            continue;
        }
        let k = if is_wall(m, b)? { 0 } else { inset(m, b)? * 256 };
        let fits = |i: i32, n: i32| i >= k && i + 512 <= n * 512 - k;
        return Ok(if fits(ix, w) && fits(iy, h) { b } else { 0 });
    }
    Ok(0)
}

/// The combat's first (alt: second) Projectile PullTarget, from the overlay.
pub(crate) fn projectile_pulls(m: &Memory, alt: bool) -> R<bool> {
    let Some((_, gid, level)) = m.data_gid() else { return missing("combat data context") };
    let col = m.overlay.data.get(&gid).and_then(|r| r.get(&(DATA_PROJ_PULL + alt as u64)));
    match col {
        Some(lv) if !lv.is_empty() => Ok(lv[level.min(lv.len() - 1)] != 0),
        _ => missing(format!("projectile PullTarget (no overlay column for gid {gid})")),
    }
}
