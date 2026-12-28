//! A trap's trigger: checks the units around it and latches when enough are present, which opens the trap's update.
use super::ability::ability_active_with_property;
use super::clocks::trigger_phase;
use super::extra_health::chars_within;
use super::hit::HP;
use super::leap::DATA_HOUSING;
use super::mem::{Ptr, R, missing};
use super::object::{combat_getter, hitpoint_getter, modifier_lookup, movement_getter};
use super::step::is_siege;
use super::target_tests::{cloaked, dashing};
use super::trap_single::TrapCalls;
use super::trap_tick::centre;

const DIRECTIONS: u64 = 0xc4;
const DAMAGE_RADIUS: u64 = 0x1d8;
pub(super) const PENETRATING: u64 = 0x1e0;
const EJECT_VICTIMS: u64 = 0x1fe;
const SPELL: u64 = 0x228;
const PROJECTILE: u64 = 0x270;
pub(super) const PROJECTILE_COUNT: u64 = 0x278;
/// `TriggersTraps` and the ability property that overrides it.
const CHAR_TRIGGERS: u64 = 0x129;
const ABILITY_TRIGGERS: u64 = 0x3dc;
const PROP_TRIGGERS: i32 = 0x5d;

pub fn trigger_tick(c: &mut impl TrapCalls, trig: Ptr) -> R<()> {
    if !trigger_phase(c, trig)? {
        return Ok(());
    }
    let trap = c.ptr(trig, 8, "trigger+0x8 owner")?;
    let d = c.ptr(trap, 0x18, "trap+0x18 data")?;
    no_box(c, d)?;
    let sums = !counts_one(c, d)?;
    let radius = c.i32(trig, 0x1c, "trigger+0x1c radius")?;
    let need = c.i32(trig, 0x20, "trigger+0x20 housing")?;
    let at = centre(c, trap)?;
    let mut total = 0i32;
    for ch in chars_within(c, at, radius, 0)? {
        if path_leaping(c, ch)? || !triggers_traps(c, ch)? {
            continue;
        }
        let w = weight(c, trig, ch, need)?;
        if w <= 0 {
            continue;
        }
        total = if sums { total.wrapping_add(w) } else { w };
        if need <= total {
            return c.write(trig + 0x28, 1, 1, "trigger+0x28 latched");
        }
    }
    Ok(())
}

fn no_box(c: &mut impl TrapCalls, d: Ptr) -> R<()> {
    if c.def_word(d, DIRECTIONS, "TrapData+0xc4 DirectionCount")? > 0
        || c.def_word(d, PENETRATING, "TrapData+0x1e0 PenetratingProjectile")? != 0 {
        return missing("unsupported directional trap box");
    }
    Ok(())
}

/// A newly placed character heavy enough for the trap latches it at once, outside the check phase.
pub fn placement_check(c: &mut impl TrapCalls, trig: Ptr, ch: Ptr) -> R<()> {
    if c.u8(trig, 0x28, "trigger+0x28 latched")? != 0 || !triggers_traps(c, ch)? {
        return Ok(());
    }
    let trap = c.ptr(trig, 8, "trigger+0x8 owner")?;
    let (x, y) = centre(c, trap)?;
    let radius = c.i32(trig, 0x1c, "trigger+0x1c radius")?;
    let (dx, dy) = (c.i32(ch, 0x20, "char+0x20 x")?.wrapping_sub(x), c.i32(ch, 0x24, "char+0x24 y")?.wrapping_sub(y));
    if dx.abs() > radius || dy.abs() > radius {
        return Ok(());
    }
    let d = c.ptr(trap, 0x18, "trap+0x18 data")?;
    no_box(c, d)?;
    if (radius.wrapping_mul(radius) as u32) <= dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) as u32 {
        return Ok(());
    }
    let need = c.i32(trig, 0x20, "trigger+0x20 housing")?;
    let w = weight(c, trig, ch, need)?;
    if w > 0 && need <= w {
        c.write(trig + 0x28, 1, 1, "trigger+0x28 latched")?;
    }
    Ok(())
}

/// A trap with no area, eject or spell and at most one projectile needs one unit heavy enough. The others sum the units
/// in the radius.
pub(super) fn counts_one(c: &mut impl TrapCalls, d: Ptr) -> R<bool> {
    if c.level_word(d, DAMAGE_RADIUS, 0, "TrapData+0x1d8 DamageRadius")? != 0
        || c.def_word(d, EJECT_VICTIMS, "TrapData+0x1fe EjectVictims")? != 0
        || c.def_word(d, SPELL, "TrapData+0x228 Spell")? != 0 {
        return Ok(false);
    }
    Ok(c.level_word(d, PROJECTILE, 0, "TrapData+0x270 Projectile")? == 0
        || c.level_word(d, PROJECTILE_COUNT, 0, "TrapData+0x278 MaxProjectileCount")? < 2)
}

/// mov +0x5c > 0 with the path-leap byte +0x64.
fn path_leaping(c: &mut impl TrapCalls, ch: Ptr) -> R<bool> {
    let mov = movement_getter(c, ch)?;
    Ok(mov != 0 && c.i32(mov, 0x5c, "mov+0x5c leap")? >= 1 && c.u8(mov, 0x64, "mov+0x64 path leap")? != 0)
}

/// An active ability can override the character's own flag.
fn triggers_traps(c: &mut impl TrapCalls, ch: Ptr) -> R<bool> {
    let mods = modifier_lookup(c, ch)?;
    if mods != 0 {
        for a in c.ptr_list(mods, 0x18, 0x24, "abilities+0x18 list")? {
            if ability_active_with_property(c, a, PROP_TRIGGERS)? {
                let data = c.ptr(a, 0x18, "ability+0x18 data")?;
                return Ok(c.u8(data, ABILITY_TRIGGERS, "ability data+0x3dc TriggersTraps")? != 0);
            }
        }
    }
    let data = c.ptr(ch, 0x18, "obj+0x18 data")?;
    Ok(c.def_word(data, CHAR_TRIGGERS, "CharacterData+0x129 TriggersTraps")? != 0)
}

/// The unit's trigger weight: its housing, the whole requirement for a siege, and 0 for a unit the trap does not see.
fn weight(c: &mut impl TrapCalls, trig: Ptr, ch: Ptr, need: i32) -> R<i32> {
    if c.i32(ch, 0x144, "char+0x144 deploy delay")? > 0 || c.i32(ch, 0x148, "char+0x148 spawn idle")? > 0
        || dashing(c, ch)? {
        return Ok(0);
    }
    let hp = hitpoint_getter(c, ch)?;
    if hp != 0 && (c.i32(hp, 0x14, "hp+0x14 team")? == 1 || c.hp_i32(hp, HP, "hp+0x20 hp")? < 1) {
        return Ok(0);
    }
    if c.i32(trig, 0x24, "trigger+0x24 housing cap")? > 0 {
        return missing("unsupported housing cap (trigger +0x24)");
    }
    let combat = combat_getter(c, ch)?;
    if combat != 0 && (c.i32(combat, 0x278, "combat+0x278")? > 0 || c.ptr(combat, 0x4a0, "combat+0x4a0")? != 0) {
        return Ok(0);
    }
    let flying = c.u8(ch, 0x190, "char+0x190 flying")? != 0;
    let sees = if flying { c.u8(trig, 0x29, "trigger+0x29 air")? } else { c.u8(trig, 0x2a, "trigger+0x2a ground")? };
    if sees == 0 {
        return Ok(0);
    }
    if !flying {
        let mov = movement_getter(c, ch)?;
        if mov != 0 && c.u8(mov, 0x64, "mov+0x64 path leap")? != 0 {
            return Ok(0);
        }
    }
    if c.u8(trig, 0x2b, "trigger+0x2b sees cloaked")? == 0 && cloaked(c, ch)? {
        return Ok(0);
    }
    if need >= 1 && is_siege(c, ch)? {
        return Ok(need);
    }
    let data = c.ptr(ch, 0x18, "obj+0x18 data")?;
    let lvl = c.i32(ch, 0x140, "char+0x140 level")?;
    Ok(c.level_word(data, DATA_HOUSING, lvl, "CharacterData HousingSpace")? as i32)
}
