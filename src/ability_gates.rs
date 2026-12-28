//! The delays before an ability activates and before it deactivates.
use super::ability_activate::{activate, heal_on_activation, lv_i32, lv_u8, set_active, share_activations};
use super::ability_arrow::ArrowCalls;
use super::ability_deactivate::deactivate;
use super::ability_update::triggers;
use super::mem::{Mem, Ptr, R};
use super::object::hp_0_test;

fn now(c: &mut impl Mem, ab: Ptr) -> R<i32> {
    c.i32(ab, 0xf0, "ability+0xf0 clock")
}

/// Returns true while the activation is pending and on the call that activates.
pub(super) fn delay_gate(c: &mut impl ArrowCalls, ab: Ptr) -> R<bool> {
    if c.u8(ab, 0xca, "ability+0xca active")? == 0 && triggers(c, ab)? {
        delay_start(c, ab)?;
    } else if c.u8(ab, 0xce, "ability+0xce pending")? != 0
        && lv_i32(c, ab, 0x130)? < now(c, ab)?.wrapping_sub(c.i32(ab, 0x120, "ability+0x120 pending since")?)
    {
        c.write(ab + 0xce, 2, 0x100, "ability+0xce pending / +0xcf activating")?;
        activate(c, ab)?;
        c.write(ab + 0xcf, 1, 0, "ability+0xcf activating")?;
        return Ok(true);
    }
    Ok(c.u8(ab, 0xce, "ability+0xce pending")? != 0)
}

/// The ability counts as active while its delay runs.
fn delay_start(c: &mut impl ArrowCalls, ab: Ptr) -> R<()> {
    let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
    c.write(ab + 0xce, 1, 1, "ability+0xce pending")?;
    let t = now(c, ab)?;
    c.set_i32(ab, 0x120, t, "ability+0x120 pending since")?;
    let d = c.ptr(ab, 0x18, "ability+0x18 data")?;
    if c.u8(d, 0x2ba, "ability data+0x2ba")? == 0 {
        let alive = hp_0_test(c, owner)?;
        heal_on_activation(c, ab, owner, alive)?;
        let combat = c.ptr(ab, 0x40, "ability+0x40 combat")?;
        if combat != 0 {
            let delay = lv_i32(c, ab, 0x130)?;
            c.set_i32(combat, 0x1a8, delay, "no combat+0x1a8 hold word")?;
            c.write(combat + 0x28, 8, 0, "no combat+0x28 target word")?;
            c.write(combat + 0x78, 8, 0, "no combat+0x78 word")?;
        }
    }
    set_active(c, ab, owner)
}

/// An ability that stops triggering is held for a delay before it deactivates.
pub(super) fn duration_gate(c: &mut impl ArrowCalls, ab: Ptr) -> R<()> {
    // Order matters: the trigger check may clear state that the hold test reads.
    let start = c.u8(ab, 0xca, "ability+0xca active")? != 0 && !triggers(c, ab)?
        && c.u8(ab, 0xd0, "ability+0xd0 held")? == 0;
    if start {
        return hold_start(c, ab);
    }
    if c.u8(ab, 0xd0, "ability+0xd0 held")? != 0
        && lv_i32(c, ab, 0x138)? < now(c, ab)?.wrapping_sub(c.i32(ab, 0x124, "ability+0x124 held since")?)
    {
        c.write(ab + 0xd0, 1, 0, "ability+0xd0 held")?;
        deactivate(c, ab)?;
    }
    Ok(())
}

/// Starting the hold also makes the combat wait it out.
fn hold_start(c: &mut impl ArrowCalls, ab: Ptr) -> R<()> {
    let t = now(c, ab)?;
    let d = c.ptr(ab, 0x18, "ability+0x18 data")?;
    c.set_i32(ab, 0x124, t, "ability+0x124 held since")?;
    c.write(ab + 0xd0, 1, 1, "ability+0xd0 held")?;
    if c.i32(d, 0x268, "ability data+0x268")? > 0 {
        c.write(ab + 8, 1, 1, "ability+0x8")?;
    }
    if lv_u8(c, ab, 0x240)? != 0 {
        let hp = c.ptr(ab, 0x48, "ability+0x48 hitpoint")?;
        if hp != 0 {
            let v = c.i32(hp, 0x20, "hp+0x20 hp")?;
            c.set_i32(ab, 0xfc, v, "ability+0xfc")?;
        }
        c.set_i32(ab, 0xf8, t, "ability+0xf8")?;
        c.set_i32(ab, 0x104, t, "ability+0x104 cooldown start")?;
        if lv_i32(c, ab, 0x160)? > 0 {
            let n = c.i32(ab, 0x114, "ability+0x114 activations")?;
            share_activations(c, ab, n, t)?;
        }
    }
    let combat = c.ptr(ab, 0x40, "ability+0x40 combat")?;
    if combat != 0 {
        let hold = lv_i32(c, ab, 0x138)?;
        c.set_i32(combat, 0x478, hold, "no combat+0x478 activation delay word")?;
    }
    Ok(())
}
