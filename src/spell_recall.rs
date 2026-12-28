//! The Recall spell: the first pulse pulls units off the field, and when the spell ends they are listed for
//! redeployment.
use super::ability::{abilities, data_has_property, immunity_check};
use super::ability_activate::lv_u8;
use super::ability_deactivate::deactivate;
use super::gear_auras;
use super::boost_aura::{housing, housing_order};
use super::extra_health::chars_within;
use super::hit::HP;
use super::mem::{Mem, Ptr, R};
use super::mover::clear_path;
use super::object::{combat_getter, hitpoint_getter, modifier_lookup, movement_getter};
use super::projectile_land::ProjCalls;
use super::area_hit::targetable;
use super::spell_status::prop_5f;
use super::spell_tick::{lv, radius, scalar};
use super::target_class::target_class;
use super::vt::data_type;

const PET: i32 = 0x48;

/// Holds living, non-immune units of the spell's team while their housing fits `RecallHousing`. A holder's first bound
/// pet comes too, outside that budget.
pub(super) fn recall(c: &mut impl ProjCalls, s: Ptr) -> R<i32> {
    let r = radius(c, s)?;
    let cap = lv(c, s, 0x418, "SpellData+0x418 RecallHousing")?;
    let at = (c.i32(s, 0x20, "spell+0x20 x")?, c.i32(s, 0x24, "spell+0x24 y")?);
    let mut chars = chars_within(c, at, r, 0)?;
    housing_order(c, &mut chars)?;
    let team = c.i32(s, 0x150, "spell+0x150 team")?;
    let mask = scalar(c, s, 0x40c, "SpellData+0x40c immunity mask")? as u32;
    let mut used = 0;
    let mut list = Vec::new();
    for ch in chars {
        let hp = hitpoint_getter(c, ch)?;
        if c.hp_i32(hp, HP, "hp+0x20 hp")? == 0 || c.i32(hp, 0x14, "hp+0x14 team")? != team
            || target_class(c, ch)? & mask != 0 || prop_5f(c, ch)? || !targetable(c, ch)? {
            continue;
        }
        if is_pet(c, ch)? && (tied(c, ch)? && master(c, ch)? != 0 || rider(c, ch)?) {
            continue;
        }
        let total = housing(c, ch)?.wrapping_add(used);
        if cap < total {
            continue;
        }
        hold_recalled(c, ch, [0; 3])?;
        list.push(ch);
        for pet in pets(c, ch)? {
            if is_pet(c, pet)? && (tied(c, pet)? || rider(c, pet)?) {
                hold_recalled(c, pet, [0; 3])?;
                list.push(pet);
                break;
            }
        }
        used = total;
        if cap <= used {
            break;
        }
    }
    let held = list.len() as i32;
    c.recall_held(s, list);
    Ok(held)
}

/// At the spell's end, hands the recall list to the level. Returns true when the list is non-empty, which keeps the
/// spell alive.
pub(super) fn hand_over(c: &mut impl ProjCalls, s: Ptr, recalled: i32) -> R<bool> {
    c.recall_handed(s);
    c.write(s + 0x178, 8, 0, "spell+0x178 recall list")?;
    Ok(recalled != 0)
}

/// The character's pets list, or else the pets naming `ch` as master.
pub(super) fn pets(c: &mut impl ProjCalls, ch: Ptr) -> R<Vec<Ptr>> {
    let pets = c.ptr(ch, 0x128, "char+0x128 pets")?;
    if pets == 0 {
        return Ok(Vec::new());
    }
    match c.ptr_list(pets, 0, 0xc, "char+0x128 pets") {
        Ok(l) => Ok(l),
        Err(_) => c.master_pets(ch),
    }
}

pub(super) fn is_pet(c: &mut impl Mem, ch: Ptr) -> R<bool> {
    let data = c.ptr(ch, 0x18, "char+0x18 data")?;
    Ok(data_type(c, data)? == PET)
}

pub(super) fn tied(c: &mut impl Mem, ch: Ptr) -> R<bool> {
    let data = c.ptr(ch, 0x18, "char+0x18 data")?;
    Ok(c.def_word(data, 0x479, "CharacterData+0x479 recalled with the master")? != 0)
}

pub(super) fn master(c: &mut impl Mem, ch: Ptr) -> R<Ptr> {
    let combat = combat_getter(c, ch)?;
    c.ptr(combat, 0x498, "combat+0x498 master")
}

pub(super) fn rider(c: &mut impl Mem, ch: Ptr) -> R<bool> {
    let mods = modifier_lookup(c, ch)?;
    Ok(mods != 0 && immunity_check(c, mods, 0x3d)?)
}

/// Holds the unit and records the heal and speed boost it gets on release.
pub(super) fn hold_recalled(c: &mut impl ProjCalls, ch: Ptr, args: [i32; 3]) -> R<()> {
    hold(c, ch, false)?;
    for (off, v) in [0x198, 0x19c, 0x1a0].into_iter().zip(args) {
        c.set_i32(ch, off, v, "char+0x198.. recall")?;
    }
    Ok(())
}

/// Takes the unit off the field: clears its path, target and debris summon and freezes its clocks. Its abilities are
/// put on hold unless `quiet` (a dash's pets).
pub(super) fn hold(c: &mut impl ProjCalls, ch: Ptr, quiet: bool) -> R<()> {
    let mov = movement_getter(c, ch)?;
    if mov != 0 {
        clear_path(c, mov)?;
        c.write(mov + 0x1a3, 1, 0, "mov+0x1a3")?;
        c.write(mov + 0x19b, 1, 0, "mov+0x19b")?;
        c.set_i32(mov, 0x5c, 0, "mov+0x5c")?;
        c.write(mov + 0x64, 2, 0, "mov+0x64")?;
        c.write(mov + 0x69, 1, 0, "mov+0x69")?;
    }
    let combat = combat_getter(c, ch)?;
    c.write(combat + 0xa0, 8, 0, "combat+0xa0")?;
    if c.u8(combat, 0x282, "combat+0x282 summon hold")? != 0 && c.ptr(combat, 0x288, "combat+0x288 debris")? != 0 {
        c.write(combat + 0x288, 8, 0, "+0x288 debris")?;
        c.write(combat + 0x281, 2, 0, "+0x281 / +0x282 summon")?;
        c.set_i32(combat, 0x198, 0, "+0x198 summon hold")?;
        c.write(combat + 0x28, 8, 0, "target")?;
        c.write(combat + 0x78, 8, 0, "goal")?;
        c.set_i32(combat, 0x1a8, 0, "pick lock")?;
    }
    c.set_i32(combat, 0x278, 54000, "combat+0x278 untargetable")?;
    c.set_i32(combat, 0x240, 0, "combat+0x240")?;
    c.write(ch + 0x18d, 1, 1, "char+0x18d held")?;
    c.set_i32(ch, 0x144, 3_600_000, "char+0x144 hold")?;
    c.write(ch + 0x194, 2, 1, "char+0x194 / +0x195 held")?;
    let mods = modifier_lookup(c, ch)?;
    if mods == 0 || quiet {
        return Ok(());
    }
    for ab in abilities(c, mods)? {
        ability_on_hold(c, ab)?;
    }
    Ok(())
}

/// A held owner loses its aura spell (unless the ability has level data), and an active dash or charge ends.
fn ability_on_hold(c: &mut impl ProjCalls, ab: Ptr) -> R<()> {
    let sp = c.ptr(ab, 0x28, "ability+0x28 aura spell")?;
    if sp != 0 && lv_u8(c, ab, 0x2c8)? == 0 {
        let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
        gear_auras::remove(c, owner, sp)?;
        c.write(ab + 0x28, 8, 0, "ability+0x28 aura spell")?;
    }
    if c.u8(ab, 0xca, "ability+0xca active")? == 0 {
        return Ok(());
    }
    let d = c.ptr(ab, 0x18, "ability+0x18 data")?;
    if data_has_property(c, d, 0x5e)? || c.i32(d, 0x268, "ability data+0x268")? > 0 {
        deactivate(c, ab)?;
    }
    Ok(())
}
