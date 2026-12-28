//! The Jump spell: its pulses make units leap walls, and its first pulse marks the walls it covers.
use super::ability::immunity_check;
use super::extra_health::chars_within;
use super::forced_drop::forced_drop;
use super::hit::HP;
use super::mem::{Ptr, R};
use super::object::{combat_getter, hitpoint_getter, hp_0_test, modifier_lookup, movement_getter};
use super::projectile_land::ProjCalls;
use super::spell_gates::gather;
use super::spell_status::prop_5f;
use super::spell_tick::{lv, radius};
use super::step::is_siege;
use super::target_tests::is_wall;

/// Makes eligible units of `side` leap. Sieges, natural jumpers, units already clipping and some active abilities are
/// excluded.
pub(super) fn jump(c: &mut impl ProjCalls, s: Ptr, at: (i32, i32), r: i32, ms: i32, side: i32) -> R<()> {
    for ch in chars_within(c, at, r, 0)? {
        let (hp, combat, mov) = (hitpoint_getter(c, ch)?, combat_getter(c, ch)?, movement_getter(c, ch)?);
        if combat == 0 || hp == 0 || mov == 0 || c.i32(hp, 0x14, "hp+0x14 team")? != side
            || c.hp_i32(hp, HP, "hp+0x20 hp")? == 0 || is_siege(c, ch)? {
            continue;
        }
        if c.i32(s, 0x150, "spell+0x150 team")? == side && prop_5f(c, ch)? {
            continue;
        }
        let data = c.ptr(ch, 0x18, "char+0x18 data")?;
        if c.def_word(data, 0x232, "CharacterData+0x232 IsJumper")? != 0 || c.u8(mov, 0x19a, "mov+0x19a no-clip")? != 0 {
            continue;
        }
        let mods = modifier_lookup(c, ch)?;
        if mods != 0 && immunity_check(c, mods, 0xb)? {
            continue;
        }
        c.ability_leap(ch, ms)?;
    }
    Ok(())
}

/// First pulse of an attacker's Jump spell with `USE_WALL_WEIGHTS_FOR_JUMP_SPELL`: walls in range are marked as jumped
/// for the spell's duration, and non-siege units targeting a wall drop it.
pub(super) fn first_pulse(c: &mut impl ProjCalls, s: Ptr) -> R<()> {
    if c.global_u8(0x89)? == 0 {
        return Ok(());
    }
    let hits = lv(c, s, 0x178, "SpellData+0x178 NumberOfHits")?;
    let t = if hits < 1 { 0x4000_0000 } else { lv(c, s, 0x188, "SpellData+0x188 TimeBetweenHitsMS")?.wrapping_mul(hits) };
    let ms = t.wrapping_sub(c.global_i32(0x270)?);
    let r = radius(c, s)?;
    let (sx, sy) = (c.i32(s, 0x20, "spell+0x20 x")?, c.i32(s, 0x24, "spell+0x24 y")?);
    for o in gather(c, sx, sy, r)? {
        if is_wall(c, o)? && hp_0_test(c, o)? {
            mark_jumped(c, o, ms)?;
        }
    }
    // War bases have no obstacles to gather here.
    c.forget_paths();
    for ch in c.area_objects(true)? {
        let combat = combat_getter(c, ch)?;
        if combat == 0 {
            continue;
        }
        let t = c.ptr(combat, 0x28, "combat+0x28 target")?;
        if t != 0 && is_wall(c, t)? && !is_siege(c, ch)? {
            forced_drop(c, combat, -1, false, false)?;
        }
    }
    Ok(())
}

/// Marks a wall as jumped for `ms`. A newly marked wall changes its tile's path cost.
fn mark_jumped(c: &mut impl ProjCalls, o: Ptr, ms: i32) -> R<()> {
    if ms > 0 {
        let fresh = c.i32(o, 0x120, "wall+0x120 jumped")? == 0;
        c.set_i32(o, 0x120, ms, "wall+0x120 jumped")?;
        if fresh {
            c.reprice_wall(o)?;
        }
    }
    Ok(())
}
