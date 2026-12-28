//! What a character's death does to abilities: its own on-death ones fire at once and friendly units are notified.
use super::ability::data_has_property;
use super::ability_activate::lv_word;
use super::ability_arrow::ArrowCalls;
use super::ability_deactivate::deactivate;
use super::ability_spawn::release;
use super::ability_update::update;
use super::bunker::housing;
use super::mem::{Ptr, R};
use super::object::{hitpoint_getter, modifier_lookup};
use super::step::DEF_SIEGE;
use super::target_tests::is_hero;

fn abilities(c: &mut impl ArrowCalls, mods: Ptr) -> R<Vec<Ptr>> {
    c.ptr_list(mods, 0x18, 0x24, "abilities+0x18 list")
}

pub trait DeathCalls: ArrowCalls {
    /// The village's character list (level +0x68 + 8·level +0x490, +8).
    fn village_characters(&mut self, ch: Ptr) -> R<Vec<Ptr>>;
    /// The village's spell list (level +0x68 + 8·level +0x490, +0x38).
    fn village_spells(&mut self) -> R<Vec<Ptr>>;
    /// Element `level` of the per-level SpellData array at `off` of spell `s`.
    fn spell_word(&mut self, s: Ptr, off: u64, level: i32, what: &str) -> R<i32>;
}

/// A death adds its housing space to teammates' abilities that count fallen troops. Sieges add nothing.
pub fn friendly_death(c: &mut impl DeathCalls, ch: Ptr) -> R<()> {
    let data = c.ptr(ch, 0x18, "char+0x18 data")?;
    if c.def_word(data, DEF_SIEGE, "CharacterData vt+0xc0 == 3")? != 0 || c.u8(ch, 0x18f, "char+0x18f")? != 0
        || c.u8(ch, 0x193, "char+0x193")? != 0 {
        return Ok(());
    }
    let hp = hitpoint_getter(c, ch)?;
    let team = c.i32(hp, 0x14, "hp+0x14 team")?;
    for s in c.village_spells()? {
        if c.u8(s, 0x15d, "spell+0x15d")? != 0 && c.u8(s, 0x15e, "spell+0x15e")? == 0
            && c.i32(s, 0x150, "spell+0x150 team")? == team {
            graveyard(c, s, data)?;
        }
    }
    let lvl = c.i32(ch, 0x140, "char+0x140 level")?;
    if housing(c, data, lvl)? <= 0 {
        return Ok(());
    }
    // Dark Crown housing, falling back to the normal housing space.
    let add = housing(c, data, 0)?;
    for o in c.village_characters(ch)? {
        if o == ch {
            continue;
        }
        let ohp = hitpoint_getter(c, o)?;
        if c.i32(ohp, 0x14, "hp+0x14 team")? != team
            || (c.u8(o, 0x194, "char+0x194")? != 0 && c.u8(o, 0x195, "char+0x195")? == 0) {
            continue;
        }
        let mods = modifier_lookup(c, o)?;
        if mods == 0 {
            continue;
        }
        for ab in abilities(c, mods)? {
            let n = c.i32(ab, 0x140, "ability+0x140 friendly housing died")?.wrapping_add(add);
            c.set_i32(ab, 0x140, n, "no ability+0x140 count of friendly housing that died")?;
            update(c, ab)?;
        }
    }
    Ok(())
}

fn graveyard(c: &mut impl DeathCalls, s: Ptr, data: Ptr) -> R<()> {
    let bonus = c.def_word(data, 0x3a8, "CharacterData +0x3a8 DefenseBonus[0]")? as i32;
    if bonus <= 0 {
        return Ok(());
    }
    let lvl = c.i32(s, 0x130, "spell+0x130 level")?;
    if c.spell_word(s, 0x420, lvl, "SpellData+0x420 GraveyardHousing")? == 0 {
        return Ok(());
    }
    let off = if c.def_word(data, 0x230, "CharacterData +0x230 IsFlying")? != 0 { 0x1c8 } else { 0x1c0 };
    let n = c.i32(s, off, "spell+0x1c0 graveyard housing")?.wrapping_add(bonus);
    c.set_i32(s, off, n, "no spell+0x1c0 graveyard housing word")
}

pub fn own_abilities(c: &mut impl ArrowCalls, ch: Ptr) -> R<()> {
    let mods = modifier_lookup(c, ch)?;
    if mods == 0 {
        return Ok(());
    }
    if c.u8(ch, 0x1a4, "char+0x1a4")? == 0 {
        for ab in abilities(c, mods)? {
            on_death(c, ab)?;
        }
    }
    if is_hero(c, ch)? {
        // Abilities that stay active after player input, processed last to first.
        for ab in abilities(c, mods)?.into_iter().rev() {
            if lv_word(c, ab, 0x168, None)? as u8 != 0 {
                end_input(c, ab)?;
            }
        }
    }
    Ok(())
}

pub(super) fn on_death(c: &mut impl ArrowCalls, ab: Ptr) -> R<()> {
    if c.u8(ab, 0xcb, "ability+0xcb")? != 0 && c.u8(ab, 0xca, "ability+0xca active")? != 0 {
        c.write(ab + 0xcc, 1, 1, "ability+0xcc")?;
    }
    c.write(ab + 0xcd, 1, 1, "ability+0xcd dying")?;
    update(c, ab)?;
    c.write(ab + 0xcd, 1, 0, "ability+0xcd dying")?;
    if c.u8(ab, 0xce, "ability+0xce")? != 0 && (c.u8(ab, 0x149, "ability+0x149")? as i8) < 0 {
        end_input(c, ab)?;
    }
    // SpawnRemainingTroopsOnDeath (+0x220[lvl]): min(TroopCount − released, TroopCount), at least 0
    if lv_word(c, ab, 0x220, None)? as u8 == 0 {
        return Ok(());
    }
    let d = c.ptr(ab, 0x18, "ability+0x18 data")?;
    let count = c.i32(d, 0x2d0, "ability data+0x2d0 TroopCount")?;
    let left = count.wrapping_sub(c.i32(ab, 0x130, "ability+0x130 released")?);
    release(c, ab, if left < 1 { 0 } else { left.min(count) })
}

fn end_input(c: &mut impl ArrowCalls, ab: Ptr) -> R<()> {
    if c.u8(ab, 0xca, "ability+0xca active")? == 0 || (c.u8(ab, 0x144, "ability+0x144")? as i8) < 0 {
        return Ok(());
    }
    if c.u8(ab, 0xce, "ability+0xce")? == 0 {
        let d = c.ptr(ab, 0x18, "ability+0x18 data")?;
        if c.i32(ab, 0x148, "ability+0x148")? == 0 && c.i32(d, 0x268, "ability data+0x268")? < 1
            && !data_has_property(c, d, 0x5e)? {
            return Ok(());
        }
    } else {
        c.write(ab + 0xce, 1, 0, "ability+0xce")?;
    }
    c.write(ab + 0xd0, 1, 0, "ability+0xd0 held")?;
    deactivate(c, ab)
}
