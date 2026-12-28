//! Removes dead and spent objects from the battle, with a removal rule for each kind of object.
use super::ability::ability_active_with_property;
use super::hit::in_battle;
use super::mem::{Mem, Ptr, R, missing};
use super::target_tests::is_hero;

/// Death show time in milliseconds, 5000 when the data says 0.
const DEATH_SHOW: u64 = 0x1a4;
/// SpellData +0x178 NumberOfHits per level
const NUMBER_OF_HITS: u64 = 0x178;
/// modifier component type 19 (owner +0x38 + 8·19 = +0xd0, bit 19 of +0x34)
const MODIFIER: u64 = 19;

/// Whether a dead or expired character can be removed. Some abilities keep the body around.
pub fn character_spent(c: &mut impl Mem, ch: Ptr) -> R<bool> {
    if c.u8(ch, 0x192, "char+0x192")? != 0 {
        return Ok(true);
    }
    let level = c.ptr(ch, 0x8, "obj+0x8 level")?;
    if !in_battle(c, level)? {
        return Ok(true);
    }
    let dead = c.i32(ch, 0x130, "char+0x130 dead clock")?;
    if c.u8(ch, 0x18f, "char+0x18f timed")? != 0 && c.i32(ch, 0x1d0, "char+0x1d0 lifetime")? < 0 {
        return Ok(dead > 1);
    }
    if held(c, ch)? {
        return Ok(false);
    }
    let data = c.ptr(ch, 0x18, "obj+0x18 data")?;
    Ok((c.def_word(data, DEATH_SHOW, "CharacterData +0x1a4 DeathShowTimeMS")? as i32) < dead)
}

/// A killed hero with a lifetime is removed on the next pass.
pub fn timed_hero_death(c: &mut impl Mem, ch: Ptr) -> R<()> {
    if !is_hero(c, ch)? || c.u8(ch, 0x18f, "char+0x18f timed")? == 0 {
        return Ok(());
    }
    let data = c.ptr(ch, 0x18, "obj+0x18 data")?;
    let show = c.def_word(data, DEATH_SHOW, "CharacterData +0x1a4 DeathShowTimeMS")? as i32;
    c.set_i32(ch, 0x130, show.wrapping_add(1), "char+0x130 dead clock")
}

/// An active ability can delay the removal of the body.
pub(super) fn held(c: &mut impl Mem, ch: Ptr) -> R<bool> {
    let m = c.ptr(ch, 0x38 + 8 * MODIFIER, "obj+0xd0 modifier")?;
    if m == 0 || c.i32(ch, 0x34, "obj+0x34 components")? >> MODIFIER & 1 == 0 {
        return Ok(false);
    }
    for a in c.ptr_list(m, 0x18, 0x24, "modifier abilities")? {
        if ability_active_with_property(c, a, 0x28)? && c.u8(a, 0xc8, "ability+0xc8")? == 0 {
            return Ok(true);
        }
    }
    Ok(false)
}

/// A projectile is spent once it has arrived and its damage delay has run out.
pub fn projectile_spent(c: &mut impl Mem, p: Ptr) -> R<bool> {
    Ok(c.u8(p, 0x1e4, "projectile+0x1e4 arrived")? != 0 && c.i32(p, 0x244, "projectile+0x244 delay")? == i32::MIN
        && c.u8(p, 0x28c, "projectile+0x28c")? == 0)
}

/// A spell is spent once it has made all its hits.
pub fn spell_spent(c: &mut impl Mem, s: Ptr) -> R<bool> {
    if c.u8(s, 0x161, "spell+0x161")? == 0 {
        return Ok(false);
    }
    if c.u8(s, 0x15f, "spell+0x15f")? != 0 {
        return Ok(c.u8(s, 0x160, "spell+0x160")? != 0);
    }
    if c.i32(s, 0x1a0, "spell+0x1a0")? == 0 {
        return Ok(true);
    }
    let level = c.ptr(s, 0x8, "obj+0x8 level")?;
    if !in_battle(c, level)? {
        return missing("unsupported spell out of battle");
    }
    let data = c.ptr(s, 0x18, "obj+0x18 data")?;
    let lvl = c.i32(s, 0x130, "spell+0x130 level")?;
    let hits = c.level_word(data, NUMBER_OF_HITS, lvl, "SpellData +0x178 NumberOfHits")? as i32;
    Ok(hits >= 1 && c.i32(s, 0x148, "spell+0x148 hits")? >= hits)
}

pub fn building_spent(c: &mut impl Mem, b: Ptr) -> R<bool> {
    Ok(c.u8(b, 0x170, "bld+0x170")? != 0)
}

/// A spent trap fades out, then is removed only within the Town Hall's trap limit. `over` says whether that limit is
/// exceeded, a case that is not implemented.
pub fn trap_spent(c: &mut impl Mem, t: Ptr, over: Option<bool>) -> R<bool> {
    let since = c.i32(t, 0x130, "trap+0x130 since trigger")?;
    let data = c.ptr(t, 0x18, "obj+0x18 data")?;
    let fade = c.def_word(data, 0x2cc, "TrapData +0x2cc FadeTimeMS")? as i32;
    if since < 0 || since < fade {
        return Ok(false);
    }
    match over {
        Some(false) => Ok(false),
        Some(true) => missing("unsupported trap over the Town Hall count (TrapData vt+0xa8)"),
        None => missing("unsupported trap removal (home Town Hall trap count)"),
    }
}
