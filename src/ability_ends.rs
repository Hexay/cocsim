//! The conditions that end an active ability.
use super::ability_activate::lv_i32;
use super::ability_conditions::buildings_destroyed;
use super::mem::{Mem, Ptr, R, missing};
use super::object::{combat_getter, hp_0_test, movement_getter};

pub(super) fn ends(c: &mut impl Mem, ab: Ptr, i: u32) -> R<bool> {
    match i {
        0 => Ok(lv_i32(c, ab, 0x248)? <= clock(c, ab)?.wrapping_sub(c.i32(ab, 0x100, "ability+0x100 activated at")?)),
        1 | 9 => {
            let combat = c.ptr(ab, 0x40, "ability+0x40 combat")?;
            if combat == 0 {
                return Ok(false);
            }
            if i == 1 {
                let hits = c.i32(combat, 0x110, "combat+0x110 hits")?.wrapping_sub(c.i32(ab, 0x10c, "ability+0x10c")?);
                Ok(lv_i32(c, ab, 0x258)? <= hits)
            } else {
                Ok(lv_i32(c, ab, 0x290)? <= c.i32(combat, 0x20, "combat+0x20")?)
            }
        }
        2 => {
            let hp = c.ptr(ab, 0x48, "ability+0x48 hitpoint")?;
            let lost = c.i32(ab, 0x108, "ability+0x108 hp at activation")?.wrapping_sub(c.i32(hp, 0x20, "hp+0x20 hp")?);
            Ok(lv_i32(c, ab, 0x250)? <= lost)
        }
        3 => Ok(clock(c, ab)? == c.i32(ab, 0xe8, "ability+0xe8")?),
        4 => {
            let hp = c.ptr(ab, 0x48, "ability+0x48 hitpoint")?;
            let hits = c.i32(hp, 0x110, "hp+0x110 hits taken")?.wrapping_sub(c.i32(ab, 0x110, "ability+0x110")?);
            Ok(lv_i32(c, ab, 0x260)? <= hits)
        }
        5 => Ok(true),
        6 => {
            let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
            let combat = combat_getter(c, owner)?;
            let master = c.ptr(combat, 0x498, "combat+0x498 master")?;
            Ok(master == 0 || !hp_0_test(c, master)?)
        }
        7 => {
            let d = c.ptr(ab, 0x18, "ability+0x18 data")?;
            Ok(c.i32(d, 0x2d0, "ability data+0x2d0 TroopCount")? <= c.i32(ab, 0x130, "ability+0x130 released")?)
        }
        8 => Ok(c.u8(ab, 0xd3, "ability+0xd3 game system")? == 0),
        10 => Ok(clock(c, ab)? == c.i32(ab, 0xec, "ability+0xec")?),
        0xc => {
            let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
            let level = c.ptr(owner, 8, "obj+0x8 level")?;
            Ok(level != 0 && lv_i32(c, ab, 0x2a0)? <= buildings_destroyed(c, level)?)
        }
        0xd => {
            let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
            let mov = movement_getter(c, owner)?;
            let follow = if mov == 0 { 0 } else { c.ptr(mov, 0x168, "mov+0x168 follow")? };
            Ok(follow != 0 && !hp_0_test(c, follow)?)
        }
        0xe => {
            let combat = c.ptr(ab, 0x40, "ability+0x40 combat")?;
            Ok(c.i32(combat, 0x278, "combat+0x278")? < 1 && c.ptr(combat, 0x4a0, "combat+0x4a0")? == 0)
        }
        0xf => {
            if c.u8(ab, 0xcd, "ability+0xcd")? != 0 {
                return Ok(true);
            }
            let hp = c.ptr(ab, 0x48, "ability+0x48 hitpoint")?;
            Ok(hp != 0 && c.i32(hp, 0x20, "hp+0x20 hp")? < 1)
        }
        0x10 => {
            let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
            let level = c.ptr(owner, 8, "obj+0x8 level")?;
            let battle = if level == 0 { 0 } else { c.ptr(level, 0x40, "level+0x40 battle")? };
            if battle == 0 {
                return Ok(false);
            }
            Ok(lv_i32(c, ab, 0x2b0)? <= c.i32(battle, 0x224, "battle+0x224 housing deployed")?)
        }
        0x11 => {
            let lv = c.ptr(ab, 0x10, "ability+0x10 level data")?;
            let want = if c.u8(lv, 0x208, "SpecialAbilityData+0x208")? == 0 { 2 } else { 1 };
            Ok(c.i32(ab, 0xd8, "ability+0xd8")? != want)
        }
        _ => missing(format!("unsupported deactivation condition {i}")),
    }
}

fn clock(c: &mut impl Mem, ab: Ptr) -> R<i32> {
    c.i32(ab, 0xf0, "ability+0xf0 clock")
}
