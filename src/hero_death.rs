//! A dying hero sheds its status effects, poison and boosts, so that a revived hero starts clean.
use super::hit::{HP, HitCalls};
use super::hp_override::override_hp;
use super::ability::immunity_check;
use super::mem::{Mem, Ptr, R};
use super::object::{modifier_lookup, movement_getter};

pub fn hero_death(c: &mut impl HitCalls, ch: Ptr, hp: Ptr) -> R<()> {
    c.set_i32(ch, 0x118, 0, "char+0x118 stun")?;
    c.set_i32(ch, 0x110, 0, "char+0x110 untargetable")?;
    c.write(ch + 0x125, 1, 0, "char+0x125")?;
    hp_clear(c, hp)?;
    let combat = c.ptr(ch, 0x40, "obj+0x40 combat")?;
    if combat != 0 {
        boosts_clear(c, combat)?;
    }
    let mov = movement_getter(c, ch)?;
    if mov != 0 {
        zero(c, mov, 0xe0, 0x110, "no mov+0xe0..+0x10c modifier durations / values")?;
    }
    Ok(())
}

/// Clears damage reductions, poison and timed max HP changes, then caps HP at the restored maximum.
fn hp_clear(c: &mut impl HitCalls, hp: Ptr) -> R<()> {
    for off in [0x74, 0x84, 0x94, 0x5c, 0x64, 0x118, 0x120] {
        c.set_i32(hp, off, 0, "no hp effect word")?;
    }
    let mut max = c.i32(hp, 0x18, "hp+0x18 base max hp")?;
    let owner = c.ptr(hp, 8, "hp+0x8 owner")?;
    let mods = modifier_lookup(c, owner)?;
    if mods != 0 && immunity_check(c, mods, 0x3e)? {
        max = override_hp(c, mods)?;
    }
    zero(c, hp, 0x34, 0x48, "no hp+0x34..+0x44 max-hp change words")?;
    c.set_i32(hp, 0x1c, max, "hp+0x1c max hp")?;
    let cur = c.hp_i32(hp, HP, "hp+0x20 hp")?;
    if cur > max {
        c.set_hp_i32(hp, HP, max, "no hp+0x20 hp word on a max-hp change")?;
    }
    Ok(())
}

pub fn boosts_clear(c: &mut impl Mem, combat: Ptr) -> R<()> {
    zero(c, combat, 0x244, 0x264, "no combat+0x244..+0x260 damage boosts")?;
    zero(c, combat, 0x3e0, 0x3f0, "no combat+0x3e0..+0x3ec attack-speed boosts")
}

fn zero(c: &mut impl Mem, o: Ptr, from: u64, to: u64, what: &'static str) -> R<()> {
    for off in (from..to).step_by(4) {
        c.set_i32(o, off, 0, what)?;
    }
    Ok(())
}
