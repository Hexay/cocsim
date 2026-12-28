//! When hidden buildings are revealed, lays each defending hero's patrol points again and moves the hero to the nearest
//! one.
use super::follow_leg::Waypoints;
use super::hit::in_battle;
use super::mem::{R, Ptr, missing};
use super::mover::clear_path;
use super::path_plan::PlanCalls;

pub fn len2_saturated((x, y): (i32, i32), (px, py): (i32, i32)) -> i32 {
    let dx = px.wrapping_sub(x);
    if (dx as u32).wrapping_sub(0xb505) < 0xfffe_95f7 {
        return i32::MAX;
    }
    let dy = py.wrapping_sub(y);
    if (dy as u32).wrapping_sub(0xb505) <= 0xfffe_95f6 {
        return i32::MAX;
    }
    let (a, b) = (dx.wrapping_mul(dx), dy.wrapping_mul(dy));
    if (a as u32 ^ 0x7fff_ffff) <= b as u32 { i32::MAX } else { a + b }
}

/// `town_hall` is the home player's Town Hall level.
pub fn flag_refresh(c: &mut impl PlanCalls, ch: Ptr, town_hall: Option<i32>) -> R<()> {
    let level = c.ptr(ch, 8, "obj+0x8 level")?;
    let kind = c.i32(level, 0x270, "level+0x270 match type")?;
    let applies = match kind {
        2 => true,
        3 => return missing("unsupported hero flag reveal in special_mode (home avatar +0x240)"),
        _ => match town_hall {
            Some(t) => t > 5,
            None => return missing("no home avatar +0x180 (town hall) for the hero flag reveal"),
        },
    };
    if !applies {
        return Ok(());
    }
    if !in_battle(c, level)? {
        return missing("unsupported hero flag reveal outside a battle (+0x150 freed, not rebuilt)");
    }
    let mov = c.ptr(ch, 0x58, "char+0x58 movement")?;
    let flag = c.ptr(mov, 0x168, "mov+0x168 follow")?;
    let pts = c.waypoint_list(mov, flag, Waypoints::Object)?;
    let here = (c.i32(ch, 0x20, "char+0x20 x")?, c.i32(ch, 0x24, "char+0x24 y")?);
    let mut best = (i32::MAX, 0);
    for (i, &p) in pts.iter().enumerate() {
        let d = len2_saturated(here, p);
        if d < best.0 {
            best = (d, i);
        }
    }
    let Some(&(x, y)) = pts.get(best.1) else { return missing("unsupported hero flag reveal with an empty patrol list") };
    let data = c.ptr(ch, 0x18, "obj+0x18 data")?;
    if c.def_word(data, 0x220, "CharacterData +0x220 Speed")? == 0 {
        return missing("unsupported heading of a speed-0 hero");
    }
    c.set_i32(ch, 0x20, x, "char+0x20 x")?;
    c.set_i32(ch, 0x24, y, "char+0x24 y")?;
    c.set_i32(mov, 0x18 + 0x58, x, "mov P+0x58 x")?;
    c.set_i32(mov, 0x18 + 0x5c, y, "mov P+0x5c y")?;
    clear_path(c, mov)
}
