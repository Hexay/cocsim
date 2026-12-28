//! The movement sub-step: hiding countdowns, stopping to engage, jump spell timers and then the position update.
use super::forced_drop::forced_drop;
use super::mem::{Ptr, R, missing};
use super::mover::{MoveCalls, atan2deg, clear_path, integrate};
use super::object::{combat_getter, hp_0_test, movement_getter};
use super::step::active;
use super::vt;

pub fn move_substep(c: &mut impl MoveCalls, mov: Ptr) -> R<()> {
    let owner = c.ptr(mov, 8, "mov+0x8 owner")?;
    let combat = combat_getter(c, owner)?;
    if c.u8(mov, 0x1a5, "mov+0x1a5 re-hide pending")? != 0 && rehide_countdown(c, mov, owner, combat)? {
        return Ok(());
    }
    if combat != 0 && c.u8(combat, 0x280, "combat+0x280 attacking")? != 0 && c.u8(mov, 0x19b, "mov+0x19b chasing")? != 0 {
        let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
        if c.u8(data, 0xdf, "data+0xdf CanAttackWhileMoving")? == 0 {
            let flying = c.u8(mov, 0x199, "mov+0x199 flying")? != 0;
            let pos = (c.i32(mov, 0x70, "mov+0x70 position")?, c.i32(mov, 0x74, "mov+0x74 position")?);
            if flying || c.passable(mov, pos.0 >> 8, pos.1 >> 8)? {
                engage_stop(c, mov, combat, pos)?;
            }
        }
    }
    if hp_0_test(c, owner)? {
        integrate(c, mov)?;
        jump_countdown(c, mov)?;
    }
    Ok(())
}

/// An inactive or dead owner drops the re-hide flag. Otherwise the countdown runs and hides the unit when it ends.
/// Returns true when the sub-step should stop here.
fn rehide_countdown(c: &mut impl MoveCalls, mov: Ptr, owner: Ptr, combat: Ptr) -> R<bool> {
    if !active(c, owner)? || !hp_0_test(c, owner)? {
        c.write(mov + 0x1a5, 1, 0, "mov+0x1a5 re-hide pending")?;
        return Ok(false);
    }
    let ms = c.i32(mov, 0x1a8, "mov+0x1a8 re-hide ms")?;
    if ms <= 0 {
        return Ok(false);
    }
    c.set_i32(mov, 0x1a8, ms - 0x10, "mov+0x1a8 re-hide ms")?;
    if ms <= 0x10 {
        if combat == 0 {
            return missing("unsupported re-hide on a combatless owner");
        }
        c.set_i32(combat, 0x278, 3_600_000, "combat+0x278 untargetable")?;
        c.write(mov + 0x1a5, 1, 0, "mov+0x1a5 re-hide pending")?;
        c.write(combat + 0x27c, 1, 1, "combat+0x27c hidden")?;
    }
    Ok(true)
}

/// Faces the ordered or current target and drops the path. A moving target is re-planned in 100 ms, otherwise the chase
/// ends.
fn engage_stop(c: &mut impl MoveCalls, mov: Ptr, combat: Ptr, pos: (i32, i32)) -> R<()> {
    let mut t = c.ptr(mov, 0x178, "mov+0x178 explicit order")?;
    if t == 0 {
        t = c.ptr(combat, 0x28, "combat+0x28 target")?;
    }
    if t != 0 {
        let (x, y) = (vt::x(c, t)?, vt::y(c, t)?);
        c.set_i32(mov, 0x6c, atan2deg((x.wrapping_sub(pos.0), y.wrapping_sub(pos.1))), "mov+0x6c heading")?;
    }
    clear_path(c, mov)?;
    if t != 0 && movement_getter(c, t)? != 0 {
        return c.set_i32(mov, 0x150, 100, "mov+0x150 repath delay");
    }
    c.write(mov + 0x19b, 1, 0, "mov+0x19b chasing")
}

/// The jump spell countdown holds at 1 while the unit stands on a blocked subtile.
fn jump_countdown(c: &mut impl MoveCalls, mov: Ptr) -> R<()> {
    let v = c.i32(mov, 0x160, "mov+0x160 jump spell")?;
    if v <= 0 {
        return Ok(());
    }
    let left = v.max(0x10) - 0x10;
    c.set_i32(mov, 0x160, left, "mov+0x160 jump spell")?;
    if c.u8(mov, 0x19a, "mov+0x19a no-clip")? == 0 {
        let pos = (c.i32(mov, 0x70, "mov+0x70 position")?, c.i32(mov, 0x74, "mov+0x74 position")?);
        let pass = c.passable(mov, pos.0 >> 8, pos.1 >> 8)?;
        c.write(mov + 0x19c, 1, !pass as u64, "mov+0x19c on blocked")?;
        if left != 0 {
            return Ok(());
        }
        if !pass {
            return c.set_i32(mov, 0x160, 1, "mov+0x160 jump spell");
        }
    } else {
        c.write(mov + 0x19c, 1, 0, "mov+0x19c on blocked")?;
        if left != 0 {
            return Ok(());
        }
    }
    if c.global_u8(0x5aa)? != 0 {
        let owner = c.ptr(mov, 8, "mov+0x8 owner")?;
        let combat = combat_getter(c, owner)?;
        if combat == 0 {
            return missing("unsupported jump spell exit on a combatless owner");
        }
        let wait = c.global_i32(0x668)?;
        forced_drop(c, combat, wait, false, false)?;
    }
    Ok(())
}

/// Copies the mover's position to its owner.
pub fn sync_position(c: &mut impl MoveCalls, owner: Ptr, mov: Ptr) -> R<()> {
    let x = c.i32(mov, 0x70, "mov+0x70 position")?;
    let y = c.i32(mov, 0x74, "mov+0x74 position")?;
    c.set_i32(owner, 0x20, x, "obj+0x20 x")?;
    c.set_i32(owner, 0x24, y, "obj+0x24 y")
}
