//! The temporary no-clip timer that lets a character walk through obstacles, and its countdown.
use super::forced_drop::forced_drop;
use super::mem::{Mem, Ptr, R, missing};
use super::mover::{MoveCalls, clear_path};
use super::object::{combat_getter, movement_getter};
use super::target_tests::is_wall;

/// Starting it drops the current target unless the unit is mid-attack on something other than a wall.
pub fn no_clip(c: &mut impl Mem, ch: Ptr, n: i32) -> R<()> {
    let combat = combat_getter(c, ch)?;
    let was = c.i32(ch, 0x150, "char+0x150 no-clip")?;
    if combat != 0 && was == 0 {
        let t = c.ptr(combat, 0x28, "combat+0x28 target")?;
        if t != 0 {
            let busy = (c.u8(combat, 0x280, "combat+0x280 attacked this tick")? != 0
                || c.i32(combat, 0x140, "combat+0x140 cool")? >= 1)
                && c.i32(combat, 0x478, "combat+0x478 activation delay")? <= 0;
            if !busy || is_wall(c, t)? {
                let wait = c.global_i32(0x668)?;
                forced_drop(c, combat, wait, false, false)?;
            }
        }
    }
    c.set_i32(ch, 0x150, was.max(n), "char+0x150 no-clip")?;
    if n > 0 {
        let mov = movement_getter(c, ch)?;
        if mov == 0 {
            return missing("no-clip start of a character without movement");
        }
        c.write(mov + 0x19a, 1, 1, "mov+0x19a no-clip")?;
    }
    Ok(())
}

/// Counts down per logic step. It does not end while the unit is on a blocked subtile, and ending clears its path and
/// target.
pub fn no_clip_tick(c: &mut impl MoveCalls, ch: Ptr) -> R<()> {
    let v = c.i32(ch, 0x150, "char+0x150 no-clip")?;
    if v < 1 {
        return Ok(());
    }
    c.set_i32(ch, 0x150, v - 1, "char+0x150 no-clip")?;
    if v > 1 {
        return Ok(());
    }
    let mov = movement_getter(c, ch)?;
    if mov == 0 {
        return missing("no-clip end of a character without movement");
    }
    let (sx, sy) = (c.i32(ch, 0x20, "char+0x20 x")? >> 8, c.i32(ch, 0x24, "char+0x24 y")? >> 8);
    if !c.passable(mov, sx, sy)? {
        return c.set_i32(ch, 0x150, 1, "char+0x150 no-clip");
    }
    c.write(mov + 0x19a, 1, 0, "mov+0x19a no-clip")?;
    if c.i32(mov, 0x9c, "mov+0x9c path nodes")? == 0 {
        return Ok(());
    }
    clear_path(c, mov)?;
    // keep = level config AcceptWallAsNewTargetOnNoClipEnding, 1 when the key is absent (not served: taken absent)
    let combat = combat_getter(c, ch)?;
    if combat == 0 {
        return missing("no-clip end of a character without combat");
    }
    forced_drop(c, combat, 1, false, true)
}
