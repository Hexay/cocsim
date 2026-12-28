//! The ability tick that checks whether anyone is within range of each proximity ability.
use super::ability_activate::lv_i32;
use super::area_hit::AreaCalls;
use super::extra_health::chars_within;
use super::hit::in_battle;
use super::mem::{Mem, Ptr, R, missing};
use super::object::{combat_getter, hitpoint_getter, hp_0_test, modifier_lookup, movement_getter};
use super::step::active;
use super::target_tests::{cloaked, dashing};
use super::vt::{flies, x, y};

/// globals +0x73c: logic steps between two tests.
const STEPS: i32 = 5;
const STATE: u64 = 0xd8;

/// Runs after the sub-step has advanced the level clock.
pub fn proximity_tick(c: &mut impl AreaCalls, ch: Ptr) -> R<()> {
    let comp = modifier_lookup(c, ch)?;
    if comp == 0 {
        return Ok(());
    }
    let mut found = Vec::new();
    let all = c.ptr_list(comp, 0x18, 0x24, "abilities+0x18 list")?;
    for &ab in all.iter().filter(|a| **a != 0) {
        if c.i32(ab, 0x144, "ability+0x144 conditions")? & 0x10_0000 != 0
            || c.i32(ab, 0x148, "ability+0x148 deactivation criteria")? & 0x2_0000 != 0 {
            found.push(ab);
        }
    }
    if found.is_empty() {
        return Ok(());
    }
    let level = c.ptr(ch, 8, "obj+0x8 level")?;
    if !in_battle(c, level)? || c.i32(ch, 0x2c, "obj+0x2c village")? != c.i32(level, 0x490, "level+0x490 village")? {
        for ab in all.into_iter().filter(|a| *a != 0) {
            c.set_i32(ab, STATE, 0, "ability+0xd8 proximity")?;
        }
        return Ok(());
    }
    if !due(c, ch, level, &all)? {
        return Ok(());
    }
    for ab in found {
        let state = test(c, ab, ch)?;
        c.set_i32(ab, STATE, state, "ability+0xd8 proximity")?;
    }
    Ok(())
}

/// The step counter starts at the owner's gid mod `STEPS` and counts every logic step from birth, dead or alive. The
/// proximity test runs on its multiples.
fn due(c: &mut impl Mem, ch: Ptr, level: Ptr, abilities: &[Ptr]) -> R<bool> {
    let t = c.i32(level, 0x60, "level+0x60 sub-step")?;
    if t & 3 != 0 {
        return missing("ability proximity tick off a logic step");
    }
    let gid = c.i32(ch, 0x30, "obj+0x30 globalID")?;
    if c.get_type(ch)? != 1 {
        // a building's component is as old as the level
        return Ok((gid % STEPS + (t >> 2)) % STEPS == 0);
    }
    let mut clock = 0;
    for &ab in abilities.iter().filter(|a| **a != 0) {
        clock = clock.max(c.i32(ab, 0xf0, "ability+0xf0 clock")?);
    }
    let steps = (t >> 2) - ((t - clock / 16) >> 2);
    // The age also includes the birth step and time held in a siege machine or portal, which the step counter counts
    // although ability clocks stop then.
    let lived = c.i32(ch, 0x134, "char+0x134 age")?.wrapping_add(c.i32(ch, 0x130, "char+0x130 dead clock")?) / 64 + 1;
    let steps = steps.max(lived);
    Ok((gid % STEPS + steps) % STEPS == 0)
}

/// The deactivation radius while active and the activation radius otherwise, each standing in for the other when unset.
fn radius(c: &mut impl Mem, ab: Ptr) -> R<i32> {
    // the overlay serves the CSV's hundredths of a tile; the loader stores (v << 9) / 100
    let on = (lv_i32(c, ab, 0x1f8)? << 9) / 100;
    let off = (lv_i32(c, ab, 0x200)? << 9) / 100;
    let held = if off < 1 { on } else { off };
    if c.u8(ab, 0xca, "ability+0xca active")? != 0 {
        return Ok(held);
    }
    Ok(if on < 1 { held } else { on })
}

/// Returns the new proximity state: 0 off, 1 nobody in range, 2 somebody in range.
fn test(c: &mut impl AreaCalls, ab: Ptr, ch: Ptr) -> R<i32> {
    let r = radius(c, ab)?;
    if r < 1 {
        return Ok(0);
    }
    let lv = c.ptr(ab, 0x10, "ability+0x10 level data")?;
    let layer = c.i32(lv, 0x214, "SpecialAbilityData+0x214 ProximityAltitude")?;
    let squad = match c.u8(lv, 0x20d, "SpecialAbilityData+0x20d ProximityIgnoreSquadMembers")? {
        1 if c.get_type(ch)? != 1 => -1,
        0 => -1,
        _ => c.i32(ch, 0x1f0, "char+0x1f0 squad")?,
    };
    let at = (x(c, ch)?, y(c, ch)?);
    for o in chars_within(c, at, r, 0)? {
        if squad >= 0 && c.i32(o, 0x1f0, "char+0x1f0 squad")? == squad {
            continue;
        }
        let high = c.u8(o, 0x190, "char+0x190 flying")? != 0;
        let seen = match layer {
            1 => true,
            2 => high,
            3 => !high,
            4 => high == flies(c, ch)?,
            _ => false,
        };
        if seen && passes(c, lv, ch, o)? {
            return Ok(2);
        }
    }
    Ok(1)
}

/// Only live, active units with hitpoints count. The ability's proximity team selects enemies, same-team fighting units
/// other than the owner and its pets, or everybody.
fn passes(c: &mut impl Mem, lv: Ptr, ch: Ptr, o: Ptr) -> R<bool> {
    let hp = hitpoint_getter(c, o)?;
    if hp == 0 || !hp_0_test(c, o)? || !active(c, o)? {
        return Ok(false);
    }
    let combat = combat_getter(c, o)?;
    let side = c.i32(lv, 0x210, "SpecialAbilityData+0x210 ProximityTeam")?;
    if side == 0 || side == 1 {
        let own = hitpoint_getter(c, ch)?;
        let same = own != 0 && c.i32(own, 0x14, "hp+0x14 team")? == c.i32(hp, 0x14, "hp+0x14 team")?;
        if same != (side == 1) {
            return Ok(false);
        }
    }
    if side == 1 {
        if o == ch || combat == 0 || movement_getter(c, o)? == 0 {
            return Ok(false);
        }
        if c.ptr(combat, 0x498, "combat+0x498 master")? == ch {
            return Ok(false);
        }
    }
    if c.u8(lv, 0x209, "SpecialAbilityData+0x209 ProximityDetectsUntargetable")? == 0 && combat != 0
        && (c.i32(combat, 0x278, "combat+0x278")? > 0 || c.ptr(combat, 0x4a0, "combat+0x4a0")? != 0) {
        return Ok(false);
    }
    if c.u8(lv, 0x20a, "SpecialAbilityData+0x20a ProximityDetectsInvisible")? == 0 && cloaked(c, o)? {
        return Ok(false);
    }
    if c.u8(lv, 0x20b, "SpecialAbilityData+0x20b ProximityDetectsDashing")? == 0 && dashing(c, o)? {
        return Ok(false);
    }
    if c.u8(lv, 0x20c, "SpecialAbilityData+0x20c ProximityRequiresCanOpenCC")? != 0 {
        let data = c.ptr(o, 0x18, "char+0x18 data")?;
        return Ok(c.def_word(data, 0x31b, "CharacterData +0x31b !DoesNotOpenCC")? != 0);
    }
    Ok(true)
}
