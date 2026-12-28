//! The spells an ability casts on activation: an aura, a spell on the owner and a spell at the target. Only character
//! owners are handled.
use super::ability::data_has_property;
use super::ability_arrow::ArrowCalls;
use super::clocks::game_object_tick;
use super::gear_auras;
use super::attach_follow::character_heading;
use super::projectile_land::ProjCalls;
use super::spell_tick::spell_tick;
use super::hit_spell::{After, HitCast, Word};
use super::mem::{Mem, Ptr, R, missing};
use super::object::{hitpoint_getter, hp_0_test};
use super::vt::{x, y};

pub fn ability_spells(c: &mut impl ArrowCalls, ab: Ptr) -> R<()> {
    let d = c.ptr(ab, 0x18, "ability+0x18 data")?;
    aura_spell(c, ab)?;
    self_spell(c, ab, d)?;
    cast_spell(c, ab, d)
}

/// Casts the aura once and keeps it, optionally carrying the owner's combat boost.
pub fn aura_spell(c: &mut impl ArrowCalls, ab: Ptr) -> R<()> {
    let d = c.ptr(ab, 0x18, "ability+0x18 data")?;
    let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
    if !data_has_property(c, d, 10)? || !hp_0_test(c, owner)? || level_mode(c, owner)? == 1 {
        return Ok(());
    }
    let boost = if c.u8(d, 0x16c, "ability data+0x16c")? != 0 {
        let combat = c.ptr(ab, 0x40, "ability+0x40 combat")?;
        if combat == 0 {
            return missing("unsupported boost of an ability without combat");
        }
        Some(spell_boost(c, combat)?)
    } else {
        None
    };
    let sp = c.ptr(ab, 0x28, "ability+0x28 aura spell")?;
    // the boost of this instant is already among the queued cast's words
    if sp == 0 && c.aura_pending(ab) {
        return Ok(());
    }
    if sp != 0 {
        return boost.map_or(Ok(()), |v| c.set_i32(sp, 0x1bc, v, "spell+0x1bc boost"));
    }
    if c.get_type(owner)? != 1 {
        return missing("unsupported aura of a non-character owner (vt+0x1e0)");
    }
    let data = c.ptr(d, 0x148, "ability data+0x148 AuraSpell")?;
    if data == 0 {
        return Ok(());
    }
    let lvl = c.i32(d, 0x164, "ability data+0x164 AuraSpellLevel")?;
    let mut words = held_words(c, owner, data, lvl)?;
    gear_auras::push(c, owner)?;
    words.extend(team_flip(c, ab, d)?);
    words.extend(boost.map(|v| (0x1bc, 4, v as u32 as u64)));
    let at = (c.i32(owner, 0x20, "char+0x20 x")?, c.i32(owner, 0x24, "char+0x24 y")?);
    let cast = cast_at(c, owner, data, lvl, at, words, After::AuraSlot(ab))?;
    c.cast_hit_spell(cast)
}

/// Setup of a spell that stays with its owner.
pub(super) fn held_words(c: &mut impl ArrowCalls, owner: Ptr, data: Ptr, lvl: i32) -> R<Vec<Word>> {
    let hp = hitpoint_getter(c, owner)?;
    let mut words: Vec<Word> = vec![(0x161, 1, 0), (0x150, 4, c.i32(hp, 0x14, "hp+0x14 team")? as u32 as u64)];
    if c.level_word(data, 0x499, 0, "SpellData+0x499 DoesNotAffectOwner")? != 0 {
        words.push((0x1d0, 8, owner));
    }
    if c.level_word(data, 0x2f0, lvl, "SpellData+0x2f0 ShieldTime")? > 0 {
        let pct = c.level_word(data, 0x2f8, lvl, "SpellData+0x2f8 ShieldProtectionPercent")? as i32;
        // Lasts one logic step.
        c.shield_add(hp, pct, 1)?;
    }
    Ok(words)
}

fn self_spell(c: &mut impl ArrowCalls, ab: Ptr, d: Ptr) -> R<()> {
    if !data_has_property(c, d, 0x1d)? {
        return Ok(());
    }
    let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
    if c.get_type(owner)? != 1 {
        return missing("unsupported self spell of a non-character owner (vt+0x1d0)");
    }
    let at = (c.i32(owner, 0x20, "char+0x20 x")?, c.i32(owner, 0x24, "char+0x24 y")?);
    on_character(c, ab, d, [(0x150, "ability data+0x150 SelfSpell"), (0x160, "ability data+0x160 SelfSpellLevel")], at)
}

/// Cast at the target's centre. Without a target nothing is cast.
fn cast_spell(c: &mut impl ArrowCalls, ab: Ptr, d: Ptr) -> R<()> {
    if !data_has_property(c, d, 0x1e)? || c.u8(d, 0x16d, "ability data+0x16d")? != 0 {
        return Ok(());
    }
    let t = c.cast_spell_target(ab)?;
    if t == 0 {
        return Ok(());
    }
    let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
    if c.get_type(owner)? != 1 {
        return missing("unsupported cast of a non-character owner");
    }
    let at = (x(c, t)?, y(c, t)?);
    on_character(c, ab, d, [(0x158, "ability data+0x158 CastSpell"), (0x168, "ability data+0x168 CastSpellLevel")], at)
}

/// Casts at `at` with the owner's team, heading and lifetime, and ticks the spell once. `cols` names the ability data's
/// spell and level columns.
fn on_character(c: &mut impl ArrowCalls, ab: Ptr, d: Ptr, cols: [(u64, &str); 2], at: (i32, i32)) -> R<()> {
    match character_cast(c, ab, d, cols, at)? {
        Some(cast) => c.cast_hit_spell(cast),
        None => Ok(()),
    }
}

/// `on_character`'s spell and words, before the build.
pub(super) fn character_cast(c: &mut impl ArrowCalls, ab: Ptr, d: Ptr, cols: [(u64, &str); 2], at: (i32, i32))
                             -> R<Option<HitCast>> {
    let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
    let data = c.ptr(d, cols[0].0, cols[0].1)?;
    if data == 0 {
        return Ok(None);
    }
    let want = c.i32(d, cols[1].0, cols[1].1)?;
    let top = c.level_word(data, 0xc8, 0, "SpellData+0xc8 level count")? as i32 - 1;
    let lvl = if want < 1 { 0 } else { want.min(top) };
    let hp = hitpoint_getter(c, owner)?;
    let mut words: Vec<Word> = vec![(0x1a8, 4, character_heading(c, owner)? as u32 as u64),
                                    (0x150, 4, c.i32(hp, 0x14, "hp+0x14 team")? as u32 as u64)];
    if c.u8(owner, 0x18f, "char+0x18f lifetime")? != 0 {
        words.push((0x1a4, 4, c.i32(owner, 0x1d0, "char+0x1d0 lifetime")?.max(0) as u32 as u64));
    }
    words.extend(team_flip(c, ab, d)?);
    let combat = c.ptr(ab, 0x40, "ability+0x40 combat")?;
    if combat != 0 && c.u8(d, 0x16c, "ability data+0x16c")? != 0 {
        words.push((0x1bc, 4, spell_boost(c, combat)? as u32 as u64));
    }
    cast_at(c, owner, data, lvl, at, words, After::Tick).map(Some)
}

/// spell_create(data, owner level, owner +0x28, owner +0x2c), setLevel, setPosition at `at`.
pub(super) fn cast_at(c: &mut impl Mem, owner: Ptr, data: Ptr, lvl: i32, at: (i32, i32), words: Vec<Word>, after: After)
           -> R<HitCast> {
    Ok(HitCast {
        data,
        level: c.ptr(owner, 8, "char+0x8 level")?,
        lvl,
        w28: c.i32(owner, 0x28, "char+0x28")?,
        w2c: c.i32(owner, 0x2c, "char+0x2c")?,
        x: at.0,
        y: at.1,
        words,
        after,
    })
}

/// Data +0x3e4: spell +0x150 = 1 − the ability's hitpoint team (−1 without one; a negative team stays).
fn team_flip(c: &mut impl Mem, ab: Ptr, d: Ptr) -> R<Option<Word>> {
    if c.u8(d, 0x3e4, "ability data+0x3e4")? == 0 {
        return Ok(None);
    }
    let hp = c.ptr(ab, 0x48, "ability+0x48 hitpoint")?;
    let t = if hp == 0 { -1 } else { c.i32(hp, 0x14, "hp+0x14 team")? };
    Ok(Some((0x150, 4, (if t >= 0 { 1 - t } else { t }) as u32 as u64)))
}

/// The owner's combat boost as carried into a spell.
fn spell_boost(c: &mut impl Mem, combat: Ptr) -> R<i32> {
    let mut v = 0;
    for off in [0x250, 0x254, 0x258] {
        v = v.max(c.i32(combat, off, "combat boost slot")?);
    }
    let extra = if c.i32(combat, 0x25c, "combat+0x25c")? >= 1 { c.i32(combat, 0x260, "combat+0x260")? } else { 0 };
    Ok(extra.wrapping_add(c.i32(combat, 0x470, "combat+0x470")?).wrapping_add(v))
}


/// A new spell gets its first tick as soon as it is cast.
pub fn first_tick(c: &mut impl ProjCalls, sp: Ptr) -> R<()> {
    game_object_tick(c, sp)?;
    let t = c.i32(sp, 0x14c, "spell+0x14c deploy effect 2 delay")?;
    if t > 0 {
        c.set_i32(sp, 0x14c, if t <= 0x40 { 0 } else { t - 0x40 }, "spell+0x14c deploy effect 2 delay")?;
    }
    spell_tick(c, sp)
}

pub(super) fn level_mode(c: &mut impl Mem, owner: Ptr) -> R<i32> {
    let level = c.ptr(owner, 8, "obj+0x8 level")?;
    let gm = c.ptr(level, 0x58, "level+0x58 game mode")?;
    c.i32(gm, 0, "game mode")
}
