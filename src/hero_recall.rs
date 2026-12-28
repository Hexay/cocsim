//! The recall ability, such as the Minion Prince's Cosmic Portal: activation picks up nearby friendly troops, and
//! deactivation also picks up the hero, its pet and summons.
use super::boost_aura::housing_order;
use super::extra_health::chars_within;
use super::leap::DATA_HOUSING;
use super::mem::{Mem, Ptr, R};
use super::object::{hitpoint_getter, hp_0_test};
use super::projectile_land::ProjCalls;
use super::spell_recall::{hold_recalled, is_pet, master, pets, rider, tied};
use super::step::is_siege;
use super::target_tests::is_hero;

pub struct Ops<C> {
    pub hold: fn(&mut C, Ptr, [i32; 3]) -> R<()>,
    pub pets: fn(&mut C, Ptr) -> R<Vec<Ptr>>,
    pub args: [i32; 3],
}

fn row(c: &mut impl Mem, ab: Ptr) -> R<Ptr> {
    c.ptr(ab, 0x18, "ability+0x18 data")
}

/// Row +0x28 > 0 and a character owner: activation and deactivation run the recall.
pub fn recalls(c: &mut impl Mem, ab: Ptr) -> R<bool> {
    let d = row(c, ab)?;
    let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
    Ok(c.i32(d, 0x28, "ability data+0x28 RecallTroopsRadius")? > 0 && c.get_type(owner)? == 1)
}

fn ops<C: ProjCalls>(c: &mut C, ab: Ptr) -> R<Ops<C>> {
    let d = row(c, ab)?;
    let args = [
        c.i32(d, 0x2c, "ability data+0x2c RecallHealPercent")?,
        c.i32(d, 0x30, "ability data+0x30 RecallSpeedBoost")?,
        c.i32(d, 0x34, "ability data+0x34 RecallSpeedBoostTimeMS")?,
    ];
    Ok(Ops { hold: hold_recalled, pets, args })
}

/// Does nothing for an owner without hit points.
pub fn open(c: &mut impl ProjCalls, ab: Ptr) -> R<()> {
    let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
    let hp = hitpoint_getter(c, owner)?;
    if hp == 0 {
        return Ok(());
    }
    let team = c.i32(hp, 0x14, "hitpoint+0x14 team")?;
    let d = row(c, ab)?;
    let cap = c.i32(d, 0x38, "ability data+0x38 RecallHousing")?;
    let r = c.i32(d, 0x28, "ability data+0x28 RecallTroopsRadius")?;
    let at = (c.i32(owner, 0x20, "char+0x20 x")?, c.i32(owner, 0x24, "char+0x24 y")?);
    let mut chars = chars_within(c, at, r, 0)?;
    if cap > 0 {
        housing_order(c, &mut chars)?;
    }
    let ops = ops(c, ab)?;
    let held = gather(c, &ops, owner, &chars, team, cap)?;
    // the client's heap list; its only reader is `close` (the object manager keeps the list itself)
    c.write(ab + 0x138, 8, ab, "ability+0x138 recall list")?;
    c.recall_ability(ab, held)
}

/// Returns the characters that fit the housing limit `cap`. A recalled hero's pet comes along outside that limit.
pub fn gather<C: Mem>(c: &mut C, ops: &Ops<C>, owner: Ptr, chars: &[Ptr], team: i32, cap: i32) -> R<Vec<Ptr>> {
    let mut list = Vec::new();
    let mut used = 0i32;
    for &ch in chars {
        if ch == owner || !hp_0_test(c, ch)? || !active(c, ch)? || c.get_type(ch)? != 1 || is_siege(c, ch)? {
            continue;
        }
        let data = c.ptr(ch, 0x18, "char+0x18 data")?;
        if c.def_word(data, 0x233, "CharacterData+0x233 IsTotem")? != 0 {
            continue;
        }
        if is_pet(c, ch)? && (tied(c, ch)? && master(c, ch)? != 0 || rider(c, ch)?) {
            continue;
        }
        let hp = hitpoint_getter(c, ch)?;
        if hp == 0 || c.i32(hp, 0x14, "hitpoint+0x14 team")? != team || held(c, ch)? {
            continue;
        }
        if cap > 0 {
            let level = c.i32(ch, 0x140, "obj+0x140 level")?;
            let h = c.level_word(data, DATA_HOUSING, level, "CharacterData HousingSpace")? as i32;
            if cap < h.wrapping_add(used) {
                continue;
            }
            used = used.wrapping_add(h);
        }
        (ops.hold)(c, ch, ops.args)?;
        list.push(ch);
        if is_hero(c, ch)? {
            tied_pet(c, ops, ch, &mut list)?;
        }
    }
    Ok(list)
}

/// vt+0x118 of a character (area_hit.rs `targetable` without the HitCalls bound).
fn active(c: &mut impl Mem, ch: Ptr) -> R<bool> {
    Ok(c.get_type(ch)? != 1 || c.i32(ch, 0x144, "char+0x144")? < 1 && c.i32(ch, 0x148, "char+0x148 spawn wait")? < 1)
}

/// Held by a recall and not released yet (+0x194 set, +0x195 clear).
fn held(c: &mut impl Mem, ch: Ptr) -> R<bool> {
    Ok(c.u8(ch, 0x194, "char+0x194 held")? != 0 && c.u8(ch, 0x195, "char+0x195 released")? == 0)
}

/// The first pet of `ch` (+0x128) that is tied (data +0x479) or riding (property 0x3d) goes when alive and not held.
fn tied_pet<C: Mem>(c: &mut C, ops: &Ops<C>, ch: Ptr, list: &mut Vec<Ptr>) -> R<()> {
    for pet in (ops.pets)(c, ch)? {
        if !is_pet(c, pet)? || !(tied(c, pet)? || rider(c, pet)?) {
            continue;
        }
        if hp_0_test(c, pet)? && !held(c, pet)? {
            (ops.hold)(c, pet, ops.args)?;
            list.push(pet);
        }
        break;
    }
    Ok(())
}

/// A living owner is held first, then its pet and summons.
pub fn close(c: &mut impl ProjCalls, ab: Ptr) -> R<()> {
    let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
    if hp_0_test(c, owner)? {
        let ops = ops(c, ab)?;
        (ops.hold)(c, owner, ops.args)?;
        let back = followers(c, &ops, owner)?;
        c.recall_close(ab, owner, back)?;
    }
    c.write(ab + 0x138, 8, 0, "ability+0x138 recall list")
}

/// The owner's tied pet, then each live summon (+0x158, count +0x164) alive, active and not held.
pub fn followers<C: Mem>(c: &mut C, ops: &Ops<C>, owner: Ptr) -> R<Vec<Ptr>> {
    let mut back = Vec::new();
    tied_pet(c, ops, owner, &mut back)?;
    for ch in c.ptr_list(owner, 0x158, 0x164, "char+0x158 live summons")? {
        if ch != 0 && hp_0_test(c, ch)? && active(c, ch)? && !held(c, ch)? {
            (ops.hold)(c, ch, ops.args)?;
            back.push(ch);
        }
    }
    Ok(back)
}

/// The pending recall heal, stored as a share of max HP in 1/10000.
pub fn release_heal(c: &mut impl Mem, ch: Ptr) -> R<()> {
    let pct = c.i32(ch, 0x198, "char+0x198 recall heal")?;
    let hp = hitpoint_getter(c, ch)?;
    if pct < 1 || hp == 0 {
        return Ok(());
    }
    let max = c.i32(hp, 0x1c, "hitpoint+0x1c max hp")?;
    heal(c, hp, pct.wrapping_mul(max) / 10000)?;
    c.set_i32(ch, 0x198, 0, "char+0x198 recall heal")
}

pub fn heal(c: &mut impl Mem, hp: Ptr, v: i32) -> R<()> {
    let n = c.i32(hp, 0x20, "hitpoint+0x20 hp")?.wrapping_add(v.wrapping_mul(100));
    let max = c.i32(hp, 0x1c, "hitpoint+0x1c max hp")?;
    c.set_i32(hp, 0x20, if n < 1 { 0 } else { n.min(max) }, "hitpoint+0x20 hp")
}
