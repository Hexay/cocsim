//! Redeploys units taken by the Recall spell at a chosen point, releasing them one after another.
use super::ability::immunity_check;
use super::forced_drop::forced_drop;
use super::mem::{Mem, Ptr, R, missing};
use super::mover::atan2deg;
use super::object::{combat_getter, hitpoint_getter, modifier_lookup, movement_getter};

/// Returns false when the game would refuse: a unit not held or an empty list.
pub fn redeploy(c: &mut impl Mem, level: Ptr, chars: &[Ptr], x: i32, y: i32) -> R<bool> {
    if c.u8(level, 0x47e, "level+0x47e battle started")? == 0 || chars.is_empty() {
        return Ok(false);
    }
    for &ch in chars {
        if c.u8(ch, 0x194, "char+0x194 held")? == 0 || c.u8(ch, 0x195, "char+0x195 released")? != 0 {
            return Ok(false);
        }
    }
    for (k, &ch) in chars.iter().enumerate() {
        set_position(c, ch, x, y)?;
        release_reset(c, ch, 0x80 * (k as i32 + 1), false)?;
    }
    Ok(true)
}

/// A character that cannot move also turns relative to the map centre.
pub(super) fn set_position(c: &mut impl Mem, ch: Ptr, x: i32, y: i32) -> R<()> {
    c.set_i32(ch, 0x20, x, "char+0x20 x")?;
    c.set_i32(ch, 0x24, y, "char+0x24 y")?;
    let mov = movement_getter(c, ch)?;
    if mov == 0 {
        return Ok(());
    }
    c.set_i32(mov, 0x18 + 0x58, x, "mov P+0x58 x")?;
    c.set_i32(mov, 0x18 + 0x5c, y, "mov P+0x5c y")?;
    let data = c.ptr(ch, 0x18, "obj+0x18 data")?;
    if c.def_word(data, 0x220, "CharacterData +0x220 Speed")? != 0 {
        return Ok(());
    }
    let level = c.ptr(ch, 8, "obj+0x8 level")?;
    let cx = (c.i32(level, 0x18, "level+0x18 map width")? >> 1) & !0xff;
    let cy = (c.i32(level, 0x1c, "level+0x1c map height")? >> 1) & !0xff;
    let mut heading = atan2deg((cx.wrapping_sub(x), cy.wrapping_sub(y)));
    let hp = hitpoint_getter(c, ch)?;
    if hp != 0 && c.i32(hp, 0x14, "hitpoint+0x14 team")? == 1 {
        heading = (heading + 180) % 360;
    }
    c.set_i32(mov, 0x18 + 0x54, heading, "mov P+0x54 heading")
}

/// `keep` leaves the abilities and target alone, as for a dashing unit's pets.
pub fn release_reset(c: &mut impl Mem, ch: Ptr, ms: i32, keep: bool) -> R<()> {
    super::hero_recall::release_heal(c, ch)?;
    let mods = modifier_lookup(c, ch)?;
    let hidden_ab = mods != 0 && immunity_check(c, mods, 0x3c)?;
    let data = c.ptr(ch, 0x18, "obj+0x18 data")?;
    let underground = c.def_word(data, 0x292, "CharacterData vt+0xe0 IsUnderground (+0x292)")? & 1 != 0;
    let combat = combat_getter(c, ch)?;
    if combat == 0 {
        return missing("unsupported on a combatless character");
    }
    c.set_i32(combat, 0x328, 0, "combat+0x328")?;
    c.write(combat + 0x398, 8, u64::MAX, "combat+0x398 safe position")?;
    let untargetable = if hidden_ab || underground { 3_600_000 } else { 0 };
    c.set_i32(combat, 0x278, untargetable, "combat+0x278 untargetable")?;
    c.write(combat + 0x27c, 1, u64::from(underground), "combat+0x27c hidden")?;
    if !keep {
        forced_drop(c, combat, -1, false, false)?;
    }
    c.set_i32(ch, 0x144, ms, "char+0x144 deploy delay")?;
    if ms > 0 {
        c.write(ch + 0x18d, 1, 1, "char+0x18d spawn idle pending")?;
    }
    c.write(ch + 0x195, 1, 1, "char+0x195 released")?;
    c.set_i32(ch, 0x1a8, 0, "char+0x1a8")
}
