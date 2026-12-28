//! The activation conditions of an inactive ability. Some conditions are not implemented and stop as `missing`.
use super::ability_activate::lv_i32;
use super::ability_spell::level_mode;
use super::mem::{Mem, Ptr, R, missing};
use super::object::{hp_0_test, movement_getter};
use super::target_tests::is_hero;

pub(super) fn condition(c: &mut impl Mem, ab: Ptr, owner: Ptr, i: u32) -> R<bool> {
    let now = c.i32(ab, 0xf0, "ability+0xf0 clock")?;
    Ok(match i {
        0 => lv_i32(c, ab, 0x148)? <= now.wrapping_sub(c.i32(ab, 0xf8, "ability+0xf8 ended at")?),
        1 => now == c.i32(ab, 0xe8, "ability+0xe8 input at")?,
        2 => {
            // the n-th activation needs n + 1 thresholds; the overlay serves the CSV's HP, the loader stores HP×100
            let step = lv_i32(c, ab, 0x150)?.wrapping_mul(100);
            let need = step.wrapping_add(step.wrapping_mul(c.i32(ab, 0x114, "ability+0x114 activations")?));
            need <= c.i32(ab, 0x134, "ability+0x134 damage taken")?
        }
        3 => {
            is_hero(c, owner)?
                && c.i32(owner, 0x170, "char+0x170")? == lv_i32(c, ab, 0x160)?.wrapping_sub(1)
        }
        4 => {
            let combat = c.ptr(ab, 0x40, "ability+0x40 combat")?;
            combat != 0 && {
                let hits = c.i32(combat, 0x110, "combat+0x110 hits")?.wrapping_sub(c.i32(ab, 0x10c, "ability+0x10c")?);
                lv_i32(c, ab, 0x178)?.wrapping_sub(1) <= hits
            }
        }
        5 => {
            let hp = c.ptr(ab, 0x48, "ability+0x48 hitpoint")?;
            let taken = c.i32(hp, 0x110, "hp+0x110 hits taken")?.wrapping_sub(c.i32(ab, 0x110, "ability+0x110")?);
            lv_i32(c, ab, 0x180)? <= taken
        }
        6 => c.u8(ab, 0xd1, "ability+0xd1")? != 0,
        7 => {
            if c.u8(ab, 0xcd, "ability+0xcd")? != 0 {
                return Ok(true);
            }
            let hp = c.ptr(ab, 0x48, "ability+0x48 hitpoint")?;
            hp != 0 && c.i32(hp, 0x20, "hp+0x20 hp")? < 1
        }
        8 => c.u8(ab, 0xd2, "ability+0xd2")? != 0,
        9 => c.u8(ab, 0xd3, "ability+0xd3 game system")? != 0,
        10 => battle_begun(c, ab, owner, now)?,
        0xb => lv_i32(c, ab, 0x1e0)? <= c.i32(ab, 0x140, "ability+0x140")?,
        0xd => c.u8(ab, 0xd4, "ability+0xd4")? != 0,
        0xf => {
            let hp = c.ptr(ab, 0x48, "ability+0x48 hitpoint")?;
            c.i32(hp, 0x20, "hp+0x20 hp")? > 0
        }
        0x10 => {
            let level = c.ptr(owner, 8, "obj+0x8 level")?;
            level != 0 && lv_i32(c, ab, 0x1e8)? <= buildings_destroyed(c, level)?
        }
        0x12 => {
            let level = c.ptr(owner, 8, "obj+0x8 level")?;
            level != 0 && matches!(level_mode(c, owner)?, 2 | 3 | 5)
        }
        0x13 => {
            let combat = c.ptr(ab, 0x40, "ability+0x40 combat")?;
            c.u8(combat, 0x27c, "combat+0x27c")? != 0
        }
        0x14 => {
            let lv = c.ptr(ab, 0x10, "ability+0x10 level data")?;
            let want = if c.u8(lv, 0x208, "SpecialAbilityData+0x208")? == 0 { 2 } else { 1 };
            c.i32(ab, 0xd8, "ability+0xd8")? == want
        }
        0x15 => town_hall_dead(c, owner)?,
        0xc | 0x11 => return missing(format!("unsupported activation condition {i}")),
        _ => false,
    })
}

/// Case 0x15 (ActivateAfterTownHallDies): the first Town Hall of the owner's village (ObjMgr +0x1a8, count +0x1b4) is
/// dead; a character without a movement (a guardian inside its building) never passes.
fn town_hall_dead(c: &mut impl Mem, owner: Ptr) -> R<bool> {
    let level = c.ptr(owner, 8, "obj+0x8 level")?;
    let village = c.i32(owner, 0x2c, "obj+0x2c village")? as u64;
    let mgr = if level == 0 { 0 } else { c.ptr(level, 0x68 + 8 * village, "level+0x68 ObjMgr")? };
    if mgr == 0 || c.i32(mgr, 0x1b4, "ObjMgr+0x1b4 Town Halls")? < 1 {
        return Ok(false);
    }
    let list = c.ptr(mgr, 0x1a8, "ObjMgr+0x1a8 Town Halls")?;
    let hall = c.ptr(list, 0, "Town Hall 0")?;
    if hall == 0 || (c.get_type(owner)? == 1 && movement_getter(c, owner)? == 0) {
        return Ok(false);
    }
    Ok(!hp_0_test(c, hall)?)
}

pub(super) fn buildings_destroyed(c: &mut impl Mem, level: Ptr) -> R<i32> {
    Ok(c.i32(level, 0x230, "level+0x230 counted")?.wrapping_sub(c.i32(level, 0x234, "level+0x234 standing")?))
}

/// Case 10: ActiveAfterBattleBegin (level data +0x1c8[lvl]) ≤ +0xf0 − the battle log's begin clock (level +0x40 →
/// +0x200, −1 before the battle).
fn battle_begun(c: &mut impl Mem, ab: Ptr, owner: Ptr, now: i32) -> R<bool> {
    let level = c.ptr(owner, 8, "obj+0x8 level")?;
    if level == 0 {
        return Ok(false);
    }
    let log = c.ptr(level, 0x40, "level+0x40 battle log")?;
    if log == 0 {
        return Ok(false);
    }
    let begin = c.i32(log, 0x200, "battle log+0x200 begin clock")?;
    if begin == -1 {
        return Ok(false);
    }
    Ok(lv_i32(c, ab, 0x1c8)? <= now.wrapping_sub(begin))
}
