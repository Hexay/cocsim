//! Ends an active ability: clears its flags, starts the cooldown, resets targeting and speed, and finishes any dash.
//! Some end cases stop as `missing`.
use super::ability_activate::{
    SPEED_BASE, SPEED_BONUS, active_speed_boost, extra_abilities, lv_i32, lv_u8, prop, resets_target, retarget_reset,
    set_speed, share_activations, untargetable_and_rider,
};
use super::ability_projectile::AbilityCalls;
use super::char_ctor::cdata;
use super::gear_auras;
use super::mem::{Mem, Ptr, R, missing};
use super::mover::MoveCalls;
use super::object::{combat_getter, hitpoint_getter, modifier_lookup, movement_getter};
use super::override_end::override_end;
use super::recall_redeploy::{release_reset, set_position};
use super::reflect::clear_table;
use super::spell_summon::spawn_window;
use super::trap_tick::snap_passable;
use super::vt;

pub fn deactivate(c: &mut impl AbilityCalls, ab: Ptr) -> R<()> {
    c.write(ab + 0xca, 1, 0, "ability+0xca active")?;
    c.write(ab + 0xc8, 1, 0, "ability+0xc8")?;
    let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
    if modifier_lookup(c, owner)? != 0 && extra_abilities(c, ab)? > 0 {
        return missing("unsupported extra abilities (deactivate)");
    }
    charge_spell(c, ab)?;
    let pen = c.ptr(ab, 0xb8, "ability+0xb8 penetrating list")?;
    if pen != 0 {
        c.set_i32(pen, 0xc, 0, "penetrating list count")?;
    }
    let table = c.ptr(ab, 0xc0, "ability+0xc0 reflect table")?;
    if table != 0 {
        clear_table(c, table)?;
    }
    movement_reset(c, ab, owner)?;
    if prop(c, ab, 0x5e)? {
        c.dash_end(owner)?;
    }
    if c.ptr(ab, 0x138, "ability+0x138 recall list")? != 0 {
        c.recall_shut(ab)?;
    }
    // Removing an aura from a building is not handled, as no supported cast gives a building one.
    let sp = c.ptr(ab, 0x28, "ability+0x28 aura spell")?;
    if sp != 0 && c.get_type(owner)? == 1 {
        gear_auras::remove(c, owner, sp)?;
    }
    c.write(ab + 0x28, 8, 0, "ability+0x28")?;
    cooldown(c, ab)?;
    if lv_u8(c, ab, 0x2e0)? != 0 || resets_target(c, ab)? {
        retarget_reset(c, ab)?;
    }
    if prop(c, ab, 0x38)? {
        let hp = c.ptr(ab, 0x48, "ability+0x48 hitpoint")?;
        c.ability_kill(hp)?;
    }
    untargetable_and_rider(c, ab, owner, false)?;
    if prop(c, ab, 0x5e)? {
        c.dash_pets(owner)?;
    }
    if prop(c, ab, 0x3e)? {
        let hp = c.ptr(ab, 0x48, "ability+0x48 hitpoint")?;
        c.ability_health(hp)?;
    }
    let view = c.ptr(owner, 0x10, "obj+0x10 view")?;
    if view != 0 {
        c.write(ab + 0x118, 8, 0, "ability+0x118")?;
    }
    Ok(())
}

/// Restores base speed, keeps the best bonus of the other active abilities, and applies the closing leap (not for team
/// 1 non-jumpers).
fn movement_reset(c: &mut impl AbilityCalls, ab: Ptr, owner: Ptr) -> R<()> {
    let is_char = c.get_type(owner)? == 1;
    if prop(c, ab, 8)? {
        let v = if is_char {
            let cd = c.ptr(owner, 0x18, "char+0x18 data")?;
            cdata(c, cd, 0x220, "CharacterData +0x220 Speed")? as i32
        } else {
            0
        };
        let mov = movement_getter(c, owner)?;
        if mov == 0 {
            return missing("ability speed reset without a movement");
        }
        set_speed(c, mov, SPEED_BASE, v)?;
    }
    if prop(c, ab, 0x37)? {
        let mov = movement_getter(c, owner)?;
        if mov != 0 {
            let v = active_speed_boost(c, ab, 0)?;
            set_speed(c, mov, SPEED_BONUS, v)?;
        }
    }
    if prop(c, ab, 0xb)? {
        let hp = hitpoint_getter(c, owner)?;
        let team = c.i32(hp, 0x14, "hp+0x14 team")?;
        let jumper = is_char && {
            let cd = c.ptr(owner, 0x18, "char+0x18 data")?;
            cdata(c, cd, 0x232, "CharacterData +0x232 IsJumper")? != 0
        };
        if !is_char || team != 1 && !jumper {
            let mov = movement_getter(c, owner)?;
            let ms = c.u8(mov, 0x19c, "mov+0x19c")? as i32;
            c.ability_leap(owner, ms)?;
        }
    }
    Ok(())
}

/// Held pets go to the open corner nearest the owner and are released at once. Pets handed over to a Recall spell stay
/// held.
pub fn dash_pets(c: &mut impl MoveCalls, owner: Ptr) -> R<()> {
    let pets = c.pets(owner)?;
    if pets.is_empty() {
        return Ok(());
    }
    let (x, y) = (vt::x(c, owner)?, vt::y(c, owner)?);
    let level = c.ptr(owner, 8, "obj+0x8 level")?;
    let window = spawn_window(c, level)?;
    let at = snap_passable(c, x, y, window)?.unwrap_or((x, y));
    for p in pets {
        if c.get_type(p)? == 1 && c.u8(p, 0x194, "char+0x194")? != 0 && c.u8(p, 0x195, "char+0x195")? == 0 {
            set_position(c, p, at.0, at.1)?;
            release_reset(c, p, 0, true)?;
        }
    }
    Ok(())
}

pub fn dash_end(c: &mut impl MoveCalls, owner: Ptr) -> R<()> {
    let combat = combat_getter(c, owner)?;
    if combat == 0 {
        return missing("ability dash end of an owner without combat");
    }
    override_end(c, combat, 0, 1)
}

/// A held charge is released as a spell, scaled by how full it is.
fn charge_spell(c: &mut impl AbilityCalls, ab: Ptr) -> R<()> {
    let d = c.ptr(ab, 0x18, "ability+0x18 data")?;
    let max = c.i32(d, 0x268, "ability data+0x268")?;
    if max < 1 {
        return Ok(());
    }
    let charge = c.i32(ab, 4, "ability+0x4 charge")?;
    let held = c.u8(ab, 8, "ability+0x8")? != 0;
    c.set_i32(ab, 4, 0, "ability+0x4")?;
    c.write(ab + 8, 1, 0, "ability+0x8")?;
    if held && charge >= 1 && c.ptr(d, 0x158, "ability data+0x158 spell")? != 0 {
        c.charge_burst(ab, (charge.wrapping_mul(100) / max).min(100))?;
    }
    Ok(())
}

/// The cooldown start: unless PreDeactivationDelayTime (+0x138) ≥ 1, +0xd0 clear and TriggerCooldownOnDeactivation
/// (+0x240) set.
fn cooldown(c: &mut impl Mem, ab: Ptr) -> R<()> {
    let trigger = lv_u8(c, ab, 0x240)? != 0;
    if lv_i32(c, ab, 0x138)? >= 1 && c.u8(ab, 0xd0, "ability+0xd0")? == 0 && trigger {
        return Ok(());
    }
    let hp = c.ptr(ab, 0x48, "ability+0x48 hitpoint")?;
    if hp != 0 {
        let v = c.i32(hp, 0x20, "hp+0x20 hp")?;
        c.set_i32(ab, 0xfc, v, "ability+0xfc")?;
    }
    let clock = c.i32(ab, 0xf0, "ability+0xf0 clock")?;
    c.set_i32(ab, 0xf8, clock, "ability+0xf8")?;
    if trigger {
        c.set_i32(ab, 0x104, clock, "ability+0x104 cooldown start")?;
    }
    if lv_i32(c, ab, 0x160)? > 0 {
        let (n, start) = (c.i32(ab, 0x114, "ability+0x114 activations")?, c.i32(ab, 0x104, "ability+0x104")?);
        share_activations(c, ab, n, start)?;
    }
    Ok(())
}
